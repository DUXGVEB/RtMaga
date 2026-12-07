export interface RectLike {
  left: number;
  top: number;
  width: number;
  height: number;
  right?: number;
  bottom?: number;
}

export interface SplashFlipGeometry {
  dx: number;
  dy: number;
  scale: number;
}

export type SplashPhase = "holding" | "exiting" | "done";

export type SplashExitStrategy = "flight" | "reduced" | "fallback";

export interface SplashTargetCandidate<T = unknown> {
  el: T;
  rect: RectLike;
  hidden: boolean;
}

export const SPLASH_TIMING = {
  /** Minimum centered splash hold before exit choreography starts (250-350ms target). */
  minHoldMs: 280,
  /** Hard failsafe timeout forcing splash dismissal if initialization stalls. */
  failsafeTimeoutMs: 2000,
  /** Total logo flight duration (380-450ms target). */
  flightDurationMs: 420,
  /** Short offset after flight starts before backdrop begins dissolving. */
  backdropDelayMs: 60,
  /** Splash backdrop opacity dissolve duration (280-320ms target). */
  backdropDurationMs: 300,
  /** Final crossfade overlap between splash logo and header logo (150-180ms target). */
  handoffDurationMs: 165,
  /** Delay from flight start until logo handoff crossfade begins (flight - handoff). */
  handoffDelayMs: 255,
  /** Subtle main UI / header controls opacity fade-in duration, synced with backdrop. */
  uiRevealDurationMs: 300,
  /** Reduced-motion fast opacity dismissal duration (strictly <= 150ms). */
  reducedFadeMs: 120,
  /** Fallback overlay fade-out duration when header target is missing or zero-sized. */
  fallbackFadeMs: 260,
  /** Safety slack added onto WAAPI duration for completion watchdog. */
  watchdogSlackMs: 220,
  /** Initial centered splash logo dimension in CSS pixels. */
  initialLogoSizePx: 96,
} as const;

export const BRAND_WORDMARK_DURATION_MS = 380;
export const BRAND_WORDMARK_EASING = "cubic-bezier(0.22, 1, 0.36, 1)";
export const BRAND_WORDMARK_KEYFRAMES: readonly Keyframe[] = [
  { opacity: 0, transform: "translate3d(calc(-100% - 0.625rem), 0, 0)", offset: 0 },
  { opacity: 0.45, offset: 0.28 },
  { opacity: 1, transform: "translate3d(0, 0, 0)", offset: 1 },
];

export const SPLASH_EASING = {
  /** Decelerating flight curve (power3.out / cubic-bezier(0.22, 1, 0.36, 1)). */
  flight: "cubic-bezier(0.22, 1, 0.36, 1)",
  /** Smooth backdrop & UI reveal dissolve curve (power2.out). */
  backdrop: "cubic-bezier(0.25, 0.46, 0.45, 0.94)",
  /** Delayed-drop curve for outgoing splash logo to avoid midpoint alpha dip. */
  handoffOut: "cubic-bezier(0.45, 0, 0.85, 0.55)",
  /** Early-rise curve for incoming header logo to maintain full opacity during crossfade. */
  handoffIn: "cubic-bezier(0.16, 0.84, 0.44, 1)",
} as const;

export function isValidRect(rect: RectLike | null | undefined): rect is RectLike {
  if (!rect) return false;
  return (
    Number.isFinite(rect.left) &&
    Number.isFinite(rect.top) &&
    Number.isFinite(rect.width) &&
    Number.isFinite(rect.height) &&
    rect.width > 0 &&
    rect.height > 0
  );
}

export function isRectInViewport(
  rect: RectLike,
  viewportWidth: number,
  viewportHeight: number
): boolean {
  if (!isValidRect(rect)) return false;
  if (!Number.isFinite(viewportWidth) || !Number.isFinite(viewportHeight)) return false;
  if (viewportWidth <= 0 || viewportHeight <= 0) return false;
  const right = rect.right ?? rect.left + rect.width;
  const bottom = rect.bottom ?? rect.top + rect.height;
  return right > 0 && bottom > 0 && rect.left < viewportWidth && rect.top < viewportHeight;
}

/**
 * Selects the first visible, non-zero, in-viewport header logo slot from responsive candidates
 * (e.g. desktop sidebar logo vs compact mobile top-bar logo).
 */
export function selectVisibleTargetRect<T>(
  candidates: readonly SplashTargetCandidate<T>[],
  viewportWidth: number,
  viewportHeight: number
): { el: T; rect: RectLike } | null {
  for (const candidate of candidates) {
    if (candidate.hidden) continue;
    if (!isValidRect(candidate.rect)) continue;
    if (candidate.rect.width < 4 || candidate.rect.height < 4) continue;
    if (!isRectInViewport(candidate.rect, viewportWidth, viewportHeight)) continue;
    return { el: candidate.el, rect: candidate.rect };
  }
  return null;
}

/**
 * Computes exact center-to-center translation `(dx, dy)` and uniform `scale`
 * for a FLIP shared-element flight from `splashRect` to `targetRect`.
 * Returns `null` for missing, zero-dimension, or non-finite rectangles.
 */
export function computeSplashFlipGeometry(
  splashRect: RectLike | null | undefined,
  targetRect: RectLike | null | undefined
): SplashFlipGeometry | null {
  if (!isValidRect(splashRect) || !isValidRect(targetRect)) {
    return null;
  }

  const splashCenterX = splashRect.left + splashRect.width / 2;
  const splashCenterY = splashRect.top + splashRect.height / 2;
  const targetCenterX = targetRect.left + targetRect.width / 2;
  const targetCenterY = targetRect.top + targetRect.height / 2;

  const dx = targetCenterX - splashCenterX;
  const dy = targetCenterY - splashCenterY;
  const scale = targetRect.width / splashRect.width;

  if (!Number.isFinite(dx) || !Number.isFinite(dy) || !Number.isFinite(scale) || scale <= 0) {
    return null;
  }

  return { dx, dy, scale };
}

/**
 * Formats the GPU-composited end transform for `transform-origin: center center`.
 * Order (`translate3d` before `scale`) ensures `(dx, dy)` is applied in unscaled viewport pixels.
 */
export function formatSplashFlightTransform(geom: SplashFlipGeometry): string {
  return `translate3d(${geom.dx.toFixed(2)}px, ${geom.dy.toFixed(2)}px, 0) scale(${geom.scale.toFixed(5)})`;
}

/**
 * Detects whether splash motion should be reduced, honoring both the in-app accessibility
 * toggle and the OS/browser `prefers-reduced-motion: reduce` media query.
 */
export function shouldReduceSplashMotion(
  appReduceMotion: boolean,
  osReduceMotion?: boolean
): boolean {
  if (appReduceMotion) return true;
  if (osReduceMotion !== undefined) return osReduceMotion;
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  try {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  } catch {
    return false;
  }
}

export function resolveSplashExitStrategy(opts: {
  reduceMotion: boolean;
  supportsWaapi: boolean;
  geometry: SplashFlipGeometry | null;
}): SplashExitStrategy {
  if (opts.reduceMotion) return "reduced";
  if (!opts.supportsWaapi || !opts.geometry) return "fallback";
  return "flight";
}

export interface SplashReadyResult {
  timedOut: boolean;
  cancelled: boolean;
}

export interface SplashReadyHandle {
  promise: Promise<SplashReadyResult>;
  cancel: () => void;
}

/**
 * Coordinates the splash hold period with app initialization and a hard failsafe timeout:
 * - Holds at least `minHoldMs` unless `shouldSkipHold()` returns true (e.g. reduced motion).
 * - Waits for `readyPromise` to settle before dismissing.
 * - Force-resolves with `{ timedOut: true }` if initialization exceeds `failsafeTimeoutMs`.
 */
export function createSplashReadyGate(opts: {
  readyPromise: Promise<unknown>;
  minHoldMs?: number;
  failsafeTimeoutMs?: number;
  shouldSkipHold?: () => boolean;
}): SplashReadyHandle {
  const minHoldMs = Math.max(0, opts.minHoldMs ?? SPLASH_TIMING.minHoldMs);
  const failsafeTimeoutMs = Math.max(
    minHoldMs,
    opts.failsafeTimeoutMs ?? SPLASH_TIMING.failsafeTimeoutMs
  );
  const shouldSkipHold = opts.shouldSkipHold ?? (() => false);

  let settled = false;
  let initDone = false;
  let holdDone = minHoldMs === 0 || shouldSkipHold();
  let holdTimer: ReturnType<typeof setTimeout> | null = null;
  let failsafeTimer: ReturnType<typeof setTimeout> | null = null;
  let finishFn: ((result: SplashReadyResult) => void) | null = null;

  const clearTimers = () => {
    if (holdTimer !== null) {
      clearTimeout(holdTimer);
      holdTimer = null;
    }
    if (failsafeTimer !== null) {
      clearTimeout(failsafeTimer);
      failsafeTimer = null;
    }
  };

  const resolveOnce = (result: SplashReadyResult) => {
    if (settled) return;
    settled = true;
    clearTimers();
    finishFn?.(result);
  };

  const maybeComplete = () => {
    if (settled) return;
    if (initDone && (holdDone || shouldSkipHold())) {
      resolveOnce({ timedOut: false, cancelled: false });
    }
  };

  const promise = new Promise<SplashReadyResult>((resolve) => {
    finishFn = resolve;

    if (!holdDone) {
      holdTimer = setTimeout(() => {
        holdTimer = null;
        holdDone = true;
        maybeComplete();
      }, minHoldMs);
    }

    failsafeTimer = setTimeout(() => {
      failsafeTimer = null;
      resolveOnce({ timedOut: true, cancelled: false });
    }, failsafeTimeoutMs);

    Promise.resolve(opts.readyPromise)
      .then(
        () => {
          initDone = true;
          maybeComplete();
        },
        () => {
          initDone = true;
          maybeComplete();
        }
      );
  });

  return {
    promise,
    cancel: () => resolveOnce({ timedOut: false, cancelled: true }),
  };
}
