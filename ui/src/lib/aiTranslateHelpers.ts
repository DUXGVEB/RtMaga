import type {
  AiTranslationSettings,
  CanvasStatus,
  LocalNmtPackId,
  PageRenderJson,
  ProviderModelPreset,
  TranslatedBubbleLayer,
  TranslationEngineKind,
  UrlSuggestionView,
} from "./types.ts";

export interface LangOption {
  code: string;
  label: string;
}

export const AI_SOURCE_LANG_OPTIONS: LangOption[] = [
  { code: "auto", label: "Auto" },
  { code: "ja", label: "Japanese (日本語)" },
  { code: "ko", label: "Korean (한국어)" },
  { code: "zh", label: "Chinese (简体中文)" },
  { code: "zh-TW", label: "Chinese (繁體中文)" },
  { code: "en", label: "English" },
  { code: "vi", label: "Tiếng Việt" },
  { code: "th", label: "ไทย" },
  { code: "ru", label: "Русский" },
  { code: "fr", label: "Français" },
  { code: "es", label: "Español" },
  { code: "de", label: "Deutsch" },
  { code: "id", label: "Bahasa Indonesia" },
];

export const AI_TARGET_LANG_OPTIONS: LangOption[] = [
  { code: "vi", label: "Tiếng Việt" },
  { code: "en", label: "English" },
  { code: "ja", label: "日本語" },
  { code: "zh", label: "简体中文" },
  { code: "zh-TW", label: "繁體中文" },
  { code: "ko", label: "한국어" },
  { code: "th", label: "ไทย" },
  { code: "ru", label: "Русский" },
  { code: "fr", label: "Français" },
  { code: "es", label: "Español" },
  { code: "de", label: "Deutsch" },
  { code: "id", label: "Bahasa Indonesia" },
];

export interface LocalNmtPackOption {
  id: LocalNmtPackId;
  label: string;
  quantLabel: string;
  downloadSizeLabel: string;
  recommendedRamGb: number;
  minRamMb: number;
  recommendedStorageGb: number;
  minStorageMb: number;
  tier: "fast" | "balanced" | "high_accuracy";
}

export const AI_OFFLINE_NMT_PACKS: LocalNmtPackOption[] = [
  {
    id: "mlkit_fast",
    label: "NMT Fast",
    quantLabel: "NMT · ~1s",
    downloadSizeLabel: "0.33 GB",
    recommendedRamGb: 3,
    minRamMb: 2048,
    recommendedStorageGb: 0.5,
    minStorageMb: 450,
    tier: "fast",
  },
  {
    id: "qwen3_06b",
    label: "Qwen3-0.6B",
    quantLabel: "INT4 · ~3s",
    downloadSizeLabel: "0.34 GB",
    recommendedRamGb: 4,
    minRamMb: 3584,
    recommendedStorageGb: 0.9,
    minStorageMb: 860,
    tier: "balanced",
  },
  {
    id: "hymt3_18b",
    label: "Hy-MT3-1.8B",
    quantLabel: "INT8 · ~5s",
    downloadSizeLabel: "1.83 GB",
    recommendedRamGb: 6,
    minRamMb: 5120,
    recommendedStorageGb: 3.2,
    minStorageMb: 3052,
    tier: "high_accuracy",
  },
];

export function normalizeLocalNmtPackId(raw?: string | null): LocalNmtPackId {
  const clean = (raw ?? "").trim().toLowerCase();
  if (clean === "mlkit_fast" || clean === "mlkit" || clean === "fast") {
    return "mlkit_fast";
  }
  if (
    clean === "qwen3_06b" ||
    clean === "qwen3-0.6b" ||
    clean === "0.6b" ||
    clean === "qwen35_08b" ||
    clean === "qwen3.5-0.8b" ||
    clean === "qwen35-0.8b" ||
    clean === "0.8b" ||
    clean === "08b"
  ) {
    return "qwen3_06b";
  }
  if (
    clean === "hymt3_18b" ||
    clean === "hy-mt3-1.8b" ||
    clean === "hymt3" ||
    clean === "1.8b" ||
    clean === "qwen35_2b" ||
    clean === "qwen3.5-2b" ||
    clean === "qwen35-2b" ||
    clean === "2b" ||
    clean === "qwen35_4b" ||
    clean === "qwen3.5-4b" ||
    clean === "qwen35-4b" ||
    clean === "4b"
  ) {
    return "hymt3_18b";
  }
  return "mlkit_fast";
}

export function formatLocalNmtPackLabel(raw?: string | null): string {
  const id = normalizeLocalNmtPackId(raw);
  if (id === "mlkit_fast") return "NMT Fast";
  return id === "hymt3_18b" ? "Hy-MT3-1.8B" : "Qwen3-0.6B";
}

export type LocalNmtDeviceFit = "good" | "low_ram" | "low_storage" | "unknown";

export function assessLocalNmtDeviceFit(
  pack: LocalNmtPackOption,
  deviceTotalRamMb: number,
  availableStorageMb: number,
  installed: boolean
): LocalNmtDeviceFit {
  if (deviceTotalRamMb <= 0 && availableStorageMb <= 0) {
    return "unknown";
  }
  if (deviceTotalRamMb > 0 && deviceTotalRamMb < pack.minRamMb) {
    return "low_ram";
  }
  if (!installed && availableStorageMb > 0 && availableStorageMb < pack.minStorageMb) {
    return "low_storage";
  }
  return "good";
}

export function formatBytesCompact(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 MB";
  const gb = bytes / 1_000_000_000;
  if (gb >= 1) {
    return `${gb.toFixed(2)} GB`;
  }
  const mb = bytes / 1_000_000;
  return `${Math.round(mb)} MB`;
}

export const AI_OFFLINE_OCR_PACKS: LangOption[] = [
  { code: "core", label: "PP-OCRv6 Core (JA/ZH/EN/EU, ~30 MB)" },
  { code: "ko", label: "KO (~13 MB)" },
  { code: "ru", label: "RU (~8 MB)" },
  { code: "th", label: "TH (~8 MB)" },
];

export const AI_PROVIDER_PRESETS: Record<
  Extract<TranslationEngineKind, "gemini" | "groq" | "openrouter">,
  ProviderModelPreset[]
> = {
  gemini: [
    { id: "gemini-2.5-flash-lite", label: "Gemini 2.5 Flash-Lite", badge: "fastest" },
    { id: "gemini-3.1-flash-lite", label: "Gemini 3.1 Flash-Lite", badge: "fast" },
    { id: "gemini-2.5-flash", label: "Gemini 2.5 Flash", badge: "balanced" },
  ],
  groq: [
    { id: "llama-3.1-8b-instant", label: "Llama 3.1 8B Instant", badge: "fastest" },
    { id: "qwen/qwen3-32b", label: "Qwen 3 32B", badge: "best_asian" },
  ],
  openrouter: [
    { id: "google/gemini-2.5-flash-lite", label: "Gemini 2.5 Flash-Lite", badge: "fastest" },
    { id: "qwen/qwen3-32b", label: "Qwen 3 32B", badge: "best_asian" },
    { id: "meta-llama/llama-3.1-8b-instruct", label: "Llama 3.1 8B Instruct", badge: "budget" },
  ],
};

export function canvasStatusRank(status: CanvasStatus): number {
  switch (status) {
    case "non_canvas":
      return 3;
    case "unknown":
      return 2;
    case "canvas_likely":
      return 1;
    case "canvas_confirmed":
      return 0;
  }
}

export function isCanvasProtected(status: CanvasStatus): boolean {
  return status === "canvas_confirmed" || status === "canvas_likely";
}

export function sortUrlSuggestions(items: UrlSuggestionView[]): UrlSuggestionView[] {
  return [...items].sort((a, b) => {
    if (b.effectiveChapters !== a.effectiveChapters) {
      return b.effectiveChapters - a.effectiveChapters;
    }
    const rankDiff = canvasStatusRank(b.canvasStatus) - canvasStatusRank(a.canvasStatus);
    if (rankDiff !== 0) return rankDiff;
    if (a.chapterCountEstimated !== b.chapterCountEstimated) {
      return a.chapterCountEstimated ? 1 : -1;
    }
    if (b.titleScore !== a.titleScore) {
      return b.titleScore - a.titleScore;
    }
    return a.canonicalUrl.localeCompare(b.canonicalUrl);
  });
}

export function filterUrlSuggestions(
  items: UrlSuggestionView[],
  nonCanvasOnly: boolean
): UrlSuggestionView[] {
  const sorted = sortUrlSuggestions(items);
  if (!nonCanvasOnly) return sorted;
  return sorted.filter((it) => !isCanvasProtected(it.canvasStatus));
}

export interface ProjectedBubbleRect {
  id: number;
  maskX: number;
  maskY: number;
  maskW: number;
  maskH: number;
  maskRx: number;
  textX: number;
  textY: number;
  textW: number;
  textH: number;
  fontPx: number;
  lineHeightPx: number;
  strokePx: number;
}

export function projectBubbleLayer(
  layer: TranslatedBubbleLayer,
  _render: Pick<PageRenderJson, "w" | "h">,
  canvasWidth: number,
  canvasHeight: number
): ProjectedBubbleRect {
  const fontScale = Math.max(1, canvasWidth) / 1000;
  const fontPx = Math.max(8, layer.fontPx * fontScale);
  return {
    id: layer.id,
    maskX: layer.mask.x * canvasWidth,
    maskY: layer.mask.y * canvasHeight,
    maskW: layer.mask.w * canvasWidth,
    maskH: layer.mask.h * canvasHeight,
    maskRx: Math.max(0, layer.mask.rx * Math.min(canvasWidth, canvasHeight)),
    textX: layer.textBox.x * canvasWidth,
    textY: layer.textBox.y * canvasHeight,
    textW: layer.textBox.w * canvasWidth,
    textH: layer.textBox.h * canvasHeight,
    fontPx,
    lineHeightPx: fontPx * Math.max(1.08, layer.lineHeight),
    strokePx: Math.max(0, layer.strokePx * fontScale),
  };
}

export interface FittedBubbleText {
  fontPx: number;
  lineHeightPx: number;
  lines: string[];
}

function splitWordToWidth(
  word: string,
  maxW: number,
  measure: (s: string) => number,
  out: string[]
): string {
  let sub = "";
  for (const ch of word) {
    if (sub && measure(sub + ch) > maxW) {
      out.push(sub);
      sub = ch;
    } else {
      sub += ch;
    }
  }
  return sub;
}

function wrapMeasuredWords(
  text: string,
  maxW: number,
  measure: (s: string) => number,
  allowBreakWord: boolean
): string[] | null {
  const trimmed = text.trim();
  if (!trimmed) return [];
  if (!trimmed.includes(" ")) {
    if (measure(trimmed) <= maxW) return [trimmed];
    if (!allowBreakWord) return null;
    const out: string[] = [];
    const tail = splitWordToWidth(trimmed, maxW, measure, out);
    if (tail) out.push(tail);
    return out;
  }
  const words = trimmed.split(/\s+/);
  const lines: string[] = [];
  let cur = "";
  for (const word of words) {
    if (!cur) {
      if (measure(word) > maxW) {
        if (!allowBreakWord) return null;
        cur = splitWordToWidth(word, maxW, measure, lines);
      } else {
        cur = word;
      }
    } else {
      const candidate = `${cur} ${word}`;
      if (measure(candidate) <= maxW) {
        cur = candidate;
      } else {
        lines.push(cur);
        if (measure(word) > maxW) {
          if (!allowBreakWord) return null;
          cur = splitWordToWidth(word, maxW, measure, lines);
        } else {
          cur = word;
        }
      }
    }
  }
  if (cur) lines.push(cur);
  return lines;
}

export function fitMeasuredBubbleText(
  initialLines: string[],
  fullText: string,
  boxW: number,
  boxH: number,
  startFontPx: number,
  lineHeightRatio: number,
  measureAtFont: (text: string, fontPx: number) => number
): FittedBubbleText {
  const usableW = Math.max(12, boxW * 0.96);
  const usableH = Math.max(12, boxH * 0.96);
  const lh = Math.max(1.12, lineHeightRatio);
  const cleanFull = (fullText || initialLines.join(" ")).trim();
  if (!cleanFull) {
    return { fontPx: startFontPx, lineHeightPx: startFontPx * lh, lines: [] };
  }

  const initialFits =
    initialLines.length > 0 &&
    initialLines.length * startFontPx * lh <= usableH &&
    initialLines.every((line) => measureAtFont(line, startFontPx) <= usableW);
  if (initialFits) {
    return {
      fontPx: startFontPx,
      lineHeightPx: startFontPx * lh,
      lines: initialLines,
    };
  }

  const minPx = 7.5;
  const maxPx = Math.max(startFontPx * 1.12, minPx);
  let lo = minPx;
  let hi = maxPx;
  let bestFont = minPx;
  let bestLines: string[] | null = null;

  for (let i = 0; i < 10; i += 1) {
    const mid = (lo + hi) * 0.5;
    const wrapped = wrapMeasuredWords(
      cleanFull,
      usableW,
      (s) => measureAtFont(s, mid),
      false
    );
    if (wrapped && wrapped.length * mid * lh <= usableH) {
      bestFont = mid;
      bestLines = wrapped;
      lo = mid;
    } else {
      hi = mid;
    }
  }

  if (!bestLines) {
    let bLo = minPx;
    let bHi = maxPx;
    for (let i = 0; i < 8; i += 1) {
      const mid = (bLo + bHi) * 0.5;
      const wrapped =
        wrapMeasuredWords(cleanFull, usableW, (s) => measureAtFont(s, mid), true) ?? [];
      if (wrapped.length * mid * lh <= usableH) {
        bestFont = mid;
        bestLines = wrapped;
        bLo = mid;
      } else {
        bHi = mid;
      }
    }
    if (!bestLines) {
      bestFont = minPx;
      bestLines =
        wrapMeasuredWords(cleanFull, usableW, (s) => measureAtFont(s, minPx), true) ?? [
          cleanFull,
        ];
    }
  }

  return {
    fontPx: bestFont,
    lineHeightPx: bestFont * lh,
    lines: bestLines,
  };
}

export function hitTestBubbleLayer(
  render: PageRenderJson,
  normX: number,
  normY: number
): TranslatedBubbleLayer | null {
  for (let i = render.layers.length - 1; i >= 0; i -= 1) {
    const layer = render.layers[i];
    const m = layer.mask;
    if (normX >= m.x && normX <= m.x + m.w && normY >= m.y && normY <= m.y + m.h) {
      return layer;
    }
  }
  return null;
}

export function formatTruncatedUrl(raw: string, maxLen = 58): string {
  const cleaned = raw.replace(/^https?:\/\//i, "");
  if (cleaned.length <= maxLen) return cleaned;
  return `${cleaned.slice(0, maxLen - 1)}…`;
}

export type CloudProviderEngine = Extract<
  TranslationEngineKind,
  "gemini" | "groq" | "openrouter"
>;

export type AiReadinessIssue =
  | { kind: "missing_api_key"; engine: CloudProviderEngine }
  | { kind: "missing_local_nmt"; missingPackId: LocalNmtPackId }
  | { kind: "missing_local_slm" };

export function isCloudProviderEngine(
  engine: TranslationEngineKind
): engine is CloudProviderEngine {
  return engine === "gemini" || engine === "groq" || engine === "openrouter";
}

export function getCloudApiKey(
  cfg: Pick<AiTranslationSettings, "geminiApiKey" | "groqApiKey" | "openrouterApiKey">,
  engine: CloudProviderEngine
): string {
  if (engine === "gemini") return (cfg.geminiApiKey ?? "").trim();
  if (engine === "groq") return (cfg.groqApiKey ?? "").trim();
  return (cfg.openrouterApiKey ?? "").trim();
}

export function getAiEngineReadinessIssue(
  cfg: Pick<
    AiTranslationSettings,
    | "engine"
    | "sourceLang"
    | "targetLang"
    | "geminiApiKey"
    | "groqApiKey"
    | "openrouterApiKey"
    | "localSlmEndpoint"
  > & { localNmtModel?: LocalNmtPackId | string | null },
  _appLang: string,
  downloadedNmtPacks?: readonly string[] | null,
  _overrideSourceLang?: string | null,
  _overrideTargetLang?: string | null
): AiReadinessIssue | null {
  if (isCloudProviderEngine(cfg.engine)) {
    if (!getCloudApiKey(cfg, cfg.engine)) {
      return { kind: "missing_api_key", engine: cfg.engine };
    }
    return null;
  }
  if (cfg.engine === "local_slm") {
    if (!(cfg.localSlmEndpoint ?? "").trim()) {
      return { kind: "missing_local_slm" };
    }
    return null;
  }
  if (cfg.engine === "local_nmt" && Array.isArray(downloadedNmtPacks)) {
    const requiredPack = normalizeLocalNmtPackId(cfg.localNmtModel);
    const installed = new Set(downloadedNmtPacks.map((p) => p.trim().toLowerCase()));
    if (!installed.has(requiredPack)) {
      return { kind: "missing_local_nmt", missingPackId: requiredPack };
    }
  }
  return null;
}

export interface AiTranslateErrorLabels {
  apiKeyTitle: string;
  translateTitle: string;
  missingApiKey: string;
  invalidApiKey: string;
  providerForbidden: string;
  insufficientCredits: string;
  modelNotFound: string;
  rateLimited: string;
  networkError: string;
}

function stripAiErrorPrefix(msg: string, prefix: string): string {
  const idx = msg.indexOf(prefix);
  if (idx < 0) return "";
  const raw = msg
    .slice(idx + prefix.length)
    .replace(/^\s*:\s*/, "")
    .replace(/\bhttps?:\/\/\S+/gi, "")
    .replace(/\s+/g, " ")
    .trim();
  return raw.replace(/^http\s+\d{3}\s*:?\s*/i, "").trim();
}

function joinLabelAndReason(base: string, reason: string): string {
  if (!reason) return base;
  return `${base} (${reason})`;
}

export function formatAiTranslateInternalError(
  msg: string,
  labels: AiTranslateErrorLabels
): { title: string; detail: string } | null {
  if (msg.includes("INVALID_API_KEY")) {
    const rawTail = msg
      .slice(msg.indexOf("INVALID_API_KEY") + "INVALID_API_KEY".length)
      .replace(/^\s*:\s*/, "")
      .trim();
    if (!rawTail || rawTail.toLowerCase().includes("api key is empty")) {
      return {
        title: labels.apiKeyTitle,
        detail: labels.missingApiKey,
      };
    }
    const reason = stripAiErrorPrefix(msg, "INVALID_API_KEY");
    return {
      title: labels.apiKeyTitle,
      detail: joinLabelAndReason(labels.invalidApiKey, reason),
    };
  }
  if (msg.includes("PROVIDER_FORBIDDEN")) {
    const reason = stripAiErrorPrefix(msg, "PROVIDER_FORBIDDEN");
    return {
      title: labels.translateTitle,
      detail: joinLabelAndReason(labels.providerForbidden, reason),
    };
  }
  if (msg.includes("INSUFFICIENT_CREDITS")) {
    const reason = stripAiErrorPrefix(msg, "INSUFFICIENT_CREDITS");
    return {
      title: labels.translateTitle,
      detail: joinLabelAndReason(labels.insufficientCredits, reason),
    };
  }
  if (msg.includes("MODEL_NOT_FOUND")) {
    const reason = stripAiErrorPrefix(msg, "MODEL_NOT_FOUND");
    return {
      title: labels.translateTitle,
      detail: joinLabelAndReason(labels.modelNotFound, reason),
    };
  }
  if (msg.includes("RATE_LIMITED")) {
    const reason = stripAiErrorPrefix(msg, "RATE_LIMITED");
    return {
      title: labels.translateTitle,
      detail: joinLabelAndReason(labels.rateLimited, reason),
    };
  }
  if (msg.includes("NETWORK_OFFLINE") || msg.includes("NETWORK_ERROR")) {
    const prefix = msg.includes("NETWORK_OFFLINE") ? "NETWORK_OFFLINE" : "NETWORK_ERROR";
    const reason = stripAiErrorPrefix(msg, prefix);
    return {
      title: labels.translateTitle,
      detail: joinLabelAndReason(labels.networkError, reason),
    };
  }
  return null;
}

export interface SafeCanvasSize {
  width: number;
  height: number;
  scaleX: number;
  scaleY: number;
}

export function computeSafeCanvasSize(
  wCss: number,
  hCss: number,
  deviceDpr: number,
  maxEdge = 2048,
  maxPixels = 4_000_000
): SafeCanvasSize {
  const safeW = Math.max(1, wCss);
  const safeH = Math.max(1, hCss);
  const baseDpr = Math.max(1, Math.min(2, Number.isFinite(deviceDpr) ? deviceDpr : 1));
  let scale = baseDpr;
  const maxDim = Math.max(safeW, safeH);
  if (maxDim * scale > maxEdge) {
    scale = Math.min(scale, maxEdge / maxDim);
  }
  const projectedPixels = safeW * scale * (safeH * scale);
  if (projectedPixels > maxPixels) {
    scale = Math.min(scale, Math.sqrt(maxPixels / (safeW * safeH)));
  }
  const width = Math.max(1, Math.round(safeW * scale));
  const height = Math.max(1, Math.round(safeH * scale));
  return {
    width,
    height,
    scaleX: width / safeW,
    scaleY: height / safeH,
  };
}

export const AI_SCROLL_SETTLE_DEBOUNCE_MS = 450;
export const AI_RATE_LIMIT_COOLDOWN_MS = 8000;
export const AI_BATCH_PAGE_SIZE = 3;
export const AI_RAM_ADVISORY_DELAY_MS = 60_000;

export function shouldBatchTranslatePages(_engine: TranslationEngineKind): boolean {
  return true;
}

export function computeAiBatchPageIndices(
  focusedIdx: number,
  totalPages: number,
  batchSize = AI_BATCH_PAGE_SIZE,
  isSkipped?: (idx: number) => boolean
): number[] {
  if (!Number.isFinite(focusedIdx) || focusedIdx < 0 || totalPages <= 0) {
    return [];
  }
  const start = Math.floor(focusedIdx);
  if (start >= totalPages) return [];
  const cap = Math.max(1, Math.floor(batchSize));
  const out: number[] = [];
  for (let idx = start; idx < totalPages && out.length < cap; idx += 1) {
    if (isSkipped?.(idx)) continue;
    out.push(idx);
  }
  return out;
}

export function computeAiPrefetchTargets(
  focusedIdx: number,
  totalPages: number,
  lookahead = 1
): number[] {
  if (!Number.isFinite(focusedIdx) || focusedIdx < 0 || totalPages <= 0) {
    return [];
  }
  const safeFocused = Math.floor(focusedIdx);
  if (safeFocused >= totalPages) return [];
  const safeLookahead = Math.max(0, Math.floor(lookahead));
  const out: number[] = [];
  for (let offset = 0; offset <= safeLookahead; offset += 1) {
    const idx = safeFocused + offset;
    if (idx < totalPages) {
      out.push(idx);
    }
  }
  return out;
}

export function shouldCancelStaleAiInFlight(
  activeIdx: number | null,
  focusedIdx: number,
  maxDistance = 1
): boolean {
  if (activeIdx === null || !Number.isFinite(activeIdx) || !Number.isFinite(focusedIdx)) {
    return false;
  }
  return Math.abs(Math.floor(focusedIdx) - Math.floor(activeIdx)) > Math.max(0, maxDistance);
}

export function isAiRateLimitError(rawErr: unknown): boolean {
  const text =
    typeof rawErr === "string"
      ? rawErr
      : rawErr instanceof Error
        ? rawErr.message
        : rawErr && typeof rawErr === "object"
          ? JSON.stringify(rawErr)
          : String(rawErr ?? "");
  const upper = text.toUpperCase();
  return upper.includes("RATE_LIMITED") || upper.includes("HTTP 429") || upper.includes("STATUS 429");
}

export function isAiFatalAccountOrConfigError(rawErr: unknown): boolean {
  const text =
    typeof rawErr === "string"
      ? rawErr
      : rawErr instanceof Error
        ? rawErr.message
        : rawErr && typeof rawErr === "object"
          ? JSON.stringify(rawErr)
          : String(rawErr ?? "");
  const upper = text.toUpperCase();
  return (
    upper.includes("INSUFFICIENT_CREDITS") ||
    upper.includes("INVALID_API_KEY") ||
    upper.includes("PROVIDER_FORBIDDEN") ||
    upper.includes("MODEL_NOT_FOUND") ||
    upper.includes("LOCAL_MODEL_NOT_DOWNLOADED") ||
    upper.includes("LOCAL_NMT_OOM") ||
    upper.includes("LOCAL_NMT_UNSUPPORTED_ABI")
  );
}

function normalizeChapterUrlForCompare(raw: string): string {
  return raw.trim().replace(/\/+$/, "");
}

export interface AiRamExitPromptInput {
  aiEnabled: boolean;
  currentChapterUrl: string;
  targetChapterUrl: string;
  dismissedTargetUrls: ReadonlySet<string>;
}

export function shouldPromptAiRamExit(input: AiRamExitPromptInput): boolean {
  if (!input.aiEnabled) return false;
  const cur = normalizeChapterUrlForCompare(input.currentChapterUrl);
  const target = normalizeChapterUrlForCompare(input.targetChapterUrl);
  if (!target || target === cur) return false;
  if (input.dismissedTargetUrls.has(target)) return false;
  return true;
}
