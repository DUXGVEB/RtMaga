export interface PageDimensionSample {
  index: number;
  width: number;
  height: number;
}

export interface WebtoonDetectionResult {
  decided: boolean;
  isWebtoon: boolean;
  detectedLayout: "manga" | "webtoon" | null;
  qualifyingCount: number;
  tallCount: number;
  medianRatio: number;
}

export type PageLoadMode = "high" | "preload" | "idle" | "unload";

export function focusBrightness(
  isFocused: boolean,
  dimEnabled: boolean,
  dimLevel: number
): number {
  if (!dimEnabled || isFocused || dimLevel <= 0) return 1;
  const clamped = Math.max(0, Math.min(100, dimLevel));
  return Number((1 - (clamped / 100) * 0.85).toFixed(3));
}

export function detectWebtoonFromDimensions(
  samples: PageDimensionSample[]
): WebtoonDetectionResult {
  const ordered = [...samples].sort((a, b) => a.index - b.index);
  const qualifying: { index: number; width: number; ratio: number }[] = [];

  for (const s of ordered) {
    if (s.width < 200 || s.height < 300) continue;
    if (s.width > s.height * 1.15) continue;
    qualifying.push({ index: s.index, width: s.width, ratio: s.height / s.width });
  }

  if (qualifying.length < 2) {
    return {
      decided: false,
      isWebtoon: false,
      detectedLayout: null,
      qualifyingCount: qualifying.length,
      tallCount: 0,
      medianRatio: 0,
    };
  }

  const sorted = qualifying.map((q) => q.ratio).sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  const medianRatio =
    sorted.length % 2 === 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;

  const mangaRangeCount = qualifying.filter((q) => q.ratio >= 1.15 && q.ratio <= 1.68).length;
  const tallStrips = qualifying.filter((q) => q.ratio >= 1.85);
  const tallCount = tallStrips.length;

  const widthsMatch = (w1: number, w2: number) =>
    Math.abs(w1 - w2) <= Math.max(w1, w2) * 0.08;

  let hasConsecutiveTallStrips = false;
  for (let i = 1; i < qualifying.length; i += 1) {
    const prev = qualifying[i - 1];
    const curr = qualifying[i];
    if (prev.ratio >= 1.85 && curr.ratio >= 1.85 && widthsMatch(prev.width, curr.width)) {
      hasConsecutiveTallStrips = true;
      break;
    }
  }

  const hasTallPairWidthContinuity = tallStrips.some((a, i) =>
    tallStrips.some((b, j) => i !== j && widthsMatch(a.width, b.width))
  );

  const mangaFraction = mangaRangeCount / qualifying.length;
  const isMajorityTall = tallCount * 2 > qualifying.length;

  const isWebtoon =
    tallCount >= 2 &&
    ((medianRatio >= 1.85 && (hasTallPairWidthContinuity || isMajorityTall)) ||
      (hasConsecutiveTallStrips && mangaFraction < 0.6) ||
      (isMajorityTall && hasTallPairWidthContinuity));

  const isManga =
    !isWebtoon &&
    (mangaFraction >= 0.5 || medianRatio <= 1.68 || (qualifying.length >= 3 && tallCount < 2));

  const detectedLayout: "manga" | "webtoon" | null = isWebtoon
    ? "webtoon"
    : isManga
      ? "manga"
      : null;

  return {
    decided: detectedLayout !== null,
    isWebtoon,
    detectedLayout,
    qualifyingCount: qualifying.length,
    tallCount,
    medianRatio: Number(medianRatio.toFixed(2)),
  };
}

export function computePageLoadMode(
  pageIdx: number,
  focusedIdx: number,
  windowSize: number,
  isActiveChapter: boolean
): PageLoadMode {
  if (!isActiveChapter) {
    return pageIdx <= 1 ? "preload" : "unload";
  }

  const clampedWindow = Math.max(5, Math.min(8, Math.round(windowSize) || 6));
  const delta = pageIdx - focusedIdx;

  if (delta >= 0 && delta <= 1) {
    return "high";
  }
  if (delta >= -2 && delta <= clampedWindow) {
    return "preload";
  }
  if (delta < -5 || delta > clampedWindow + 5) {
    return "unload";
  }
  return "idle";
}

export interface RectBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface ZoomTransform {
  scale: number;
  tx: number;
  ty: number;
}

export function clampZoomPan(
  tx: number,
  ty: number,
  scale: number,
  vpWidth: number,
  vpHeight: number,
  contentRect: RectBox,
  originLeft = 0,
  originTop = 0
): { tx: number; ty: number } {
  if (scale <= 1.001) {
    return { tx: 0, ty: 0 };
  }

  const scaledW = contentRect.width * scale;
  const scaledH = contentRect.height * scale;
  const contentRight = contentRect.left + contentRect.width;
  const contentBottom = contentRect.top + contentRect.height;

  let clampedTx: number;
  if (scaledW <= vpWidth) {
    clampedTx = (vpWidth - scaledW) / 2 - originLeft - contentRect.left * scale;
  } else {
    const minTx = vpWidth - originLeft - contentRight * scale;
    const maxTx = -originLeft - contentRect.left * scale;
    clampedTx = Math.max(minTx, Math.min(maxTx, tx));
  }

  let clampedTy: number;
  if (scaledH <= vpHeight) {
    clampedTy = (vpHeight - scaledH) / 2 - originTop - contentRect.top * scale;
  } else {
    const minTy = vpHeight - originTop - contentBottom * scale;
    const maxTy = -originTop - contentRect.top * scale;
    clampedTy = Math.max(minTy, Math.min(maxTy, ty));
  }

  return {
    tx: Number(clampedTx.toFixed(2)),
    ty: Number(clampedTy.toFixed(2)),
  };
}

export function computeAnchoredZoom(
  pointerX: number,
  pointerY: number,
  current: ZoomTransform,
  targetScale: number,
  vpWidth: number,
  vpHeight: number,
  contentRect: RectBox,
  originLeft = 0,
  originTop = 0
): ZoomTransform {
  if (targetScale <= 1.001) {
    return { scale: 1, tx: 0, ty: 0 };
  }

  const safeCurScale = Math.max(0.5, current.scale);
  const lx = (pointerX - originLeft - current.tx) / safeCurScale;
  const ly = (pointerY - originTop - current.ty) / safeCurScale;

  const rawTx = pointerX - originLeft - lx * targetScale;
  const rawTy = pointerY - originTop - ly * targetScale;
  const clamped = clampZoomPan(
    rawTx,
    rawTy,
    targetScale,
    vpWidth,
    vpHeight,
    contentRect,
    originLeft,
    originTop
  );

  return {
    scale: targetScale,
    tx: clamped.tx,
    ty: clamped.ty,
  };
}

export function computeFocusedZoom(
  pointerX: number,
  pointerY: number,
  current: ZoomTransform,
  targetScale: number,
  vpWidth: number,
  vpHeight: number,
  contentRect: RectBox,
  originLeft = 0,
  originTop = 0
): ZoomTransform {
  if (targetScale <= 1.001) {
    return { scale: 1, tx: 0, ty: 0 };
  }

  const safeCurScale = Math.max(0.5, current.scale);
  const lx = (pointerX - originLeft - current.tx) / safeCurScale;
  const ly = (pointerY - originTop - current.ty) / safeCurScale;

  const rawTx = vpWidth / 2 - originLeft - lx * targetScale;
  const rawTy = vpHeight / 2 - originTop - ly * targetScale;
  const clamped = clampZoomPan(
    rawTx,
    rawTy,
    targetScale,
    vpWidth,
    vpHeight,
    contentRect,
    originLeft,
    originTop
  );

  return {
    scale: targetScale,
    tx: clamped.tx,
    ty: clamped.ty,
  };
}

export function computeVerticalSpeedMultiplier(speed: number): number {
  const s = Math.max(1, Math.min(10, Math.round(speed) || 5));
  return Number((0.55 + (s - 1) * 0.145).toFixed(3));
}

export function computeResponsiveVerticalMarginPx(
  configuredMarginPx: number,
  viewportWidth: number
): number {
  const safeMargin = Math.max(0, Math.round(configuredMarginPx || 0));
  if (safeMargin === 0) return 0;
  const safeW = Math.max(240, viewportWidth);
  const minContentWidth = Math.min(
    safeW,
    safeW < 520 ? Math.max(300, Math.round(safeW * 0.88)) : Math.max(460, Math.round(safeW * 0.65))
  );
  const maxSideMargin = Math.max(0, Math.floor((safeW - minContentWidth) / 2));
  return Math.min(safeMargin, maxSideMargin);
}

export interface VerticalAnchorTargetParams {
  currentScrollTop: number;
  viewportTop: number;
  viewportHeight: number;
  maxScrollTop: number;
  pageTop: number;
  pageHeight: number;
  intraPageRatio: number;
  viewportAnchorFraction?: number;
  atVeryTop?: boolean;
}

export function captureIntraPageFocalRatio(
  viewportTop: number,
  viewportHeight: number,
  pageTop: number,
  pageHeight: number,
  viewportAnchorFraction = 0.45
): number {
  const safeH = Math.max(1, pageHeight);
  const focalY = viewportTop + viewportHeight * viewportAnchorFraction;
  return Math.max(0, Math.min(1, (focalY - pageTop) / safeH));
}

export function computeAnchoredVerticalScrollTop(params: VerticalAnchorTargetParams): number {
  if (params.atVeryTop) {
    return 0;
  }
  const anchorFrac = params.viewportAnchorFraction ?? 0.45;
  const ratio = Math.max(0, Math.min(1, params.intraPageRatio));
  const pageTopInScroll = params.currentScrollTop + (params.pageTop - params.viewportTop);
  const targetFocalDocY = pageTopInScroll + ratio * Math.max(1, params.pageHeight);
  const rawScrollTop = Math.round(targetFocalDocY - params.viewportHeight * anchorFrac);
  const safeMax = Math.max(0, params.maxScrollTop);
  return Math.max(0, Math.min(safeMax, rawScrollTop));
}
export interface RafBatcherHooks {
  raf?: (cb: FrameRequestCallback) => number;
  cancelRaf?: (id: number) => void;
}

export interface RafReadWriteBatcher {

  schedule: <T>(key: string, read: () => T, write: (snapshot: T) => void) => void;

  cancel: (key: string) => void;

  cancelAll: () => void;

  hasPending: (key?: string) => boolean;
}

interface QueuedBatchTask {
  read: () => unknown;
  write: (snapshot: unknown) => void;
}

export function createRafReadWriteBatcher(hooks: RafBatcherHooks = {}): RafReadWriteBatcher {
  const scheduleRaf =
    hooks.raf ??
    ((cb: FrameRequestCallback) =>
      typeof window !== "undefined" ? window.requestAnimationFrame(cb) : 0);
  const clearRaf =
    hooks.cancelRaf ??
    ((id: number) => {
      if (typeof window !== "undefined") window.cancelAnimationFrame(id);
    });

  let rafId: number | null = null;
  let generation = 0;
  const tasks = new Map<string, QueuedBatchTask>();

  const flush: FrameRequestCallback = () => {
    rafId = null;
    if (tasks.size === 0) return;

    const runGen = generation;
    const batch = Array.from(tasks.values());
    tasks.clear();

    const snapshots: unknown[] = new Array(batch.length);
    for (let i = 0; i < batch.length; i += 1) {
      if (generation !== runGen) return;
      snapshots[i] = batch[i].read();
    }

    for (let i = 0; i < batch.length; i += 1) {
      if (generation !== runGen) return;
      batch[i].write(snapshots[i]);
    }
  };

  return {
    schedule<T>(key: string, read: () => T, write: (snapshot: T) => void) {
      tasks.set(key, {
        read: read as () => unknown,
        write: write as (snapshot: unknown) => void,
      });
      if (rafId === null) {
        rafId = scheduleRaf(flush);
      }
    },

    cancel(key: string) {
      tasks.delete(key);
      if (tasks.size === 0 && rafId !== null) {
        clearRaf(rafId);
        rafId = null;
      }
    },

    cancelAll() {
      generation += 1;
      tasks.clear();
      if (rafId !== null) {
        clearRaf(rafId);
        rafId = null;
      }
    },

    hasPending(key?: string) {
      if (key !== undefined) {
        return tasks.has(key);
      }
      return rafId !== null || tasks.size > 0;
    },
  };
}
