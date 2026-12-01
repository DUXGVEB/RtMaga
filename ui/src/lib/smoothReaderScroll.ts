/**
 * Pure, frame-rate-independent smooth scroll physics, wheel/keyboard normalization,
 * and continuous smoothstep dim-mode interpolation for the manga reader.
 *
 * Designed for 60–240Hz displays:
 * - Exponential-decay vertical scroller (`1 - exp(-lambda * dt)`) guarantees identical
 *   motion across any refresh rate with zero overshoot and instant interruption.
 * - Closed-form critically-damped spring horizontal track guarantees C1 velocity
 *   continuity on rapid wheel/key/drag transitions with zero overshoot.
 * - Continuous smoothstep dim interpolation produces GPU-only opacity values with
 *   zero binary snapping and zero layout thrashing.
 */

export const WHEEL_DELTA_PIXEL = 0;
export const WHEEL_DELTA_LINE = 1;
export const WHEEL_DELTA_PAGE = 2;

export type HorizontalReadingDirection = "ltr" | "rtl";

export interface WheelDeltaInput {
  deltaX: number;
  deltaY: number;
  deltaMode: number;
  viewportWidth?: number;
  viewportHeight?: number;
  lineHeightPx?: number;
}

export interface NormalizedWheelDelta {
  dx: number;
  dy: number;
  /** True when the input matches a high-precision continuous trackpad/touchpad gesture. */
  isTrackpad: boolean;
}

export interface DecayScrollState {
  current: number;
  target: number;
  active: boolean;
}

export interface DecayStepOptions {
  /** Frame delta in milliseconds (clamped to [0, 64]ms to avoid background-tab jumps). */
  dtMs: number;
  /** Exponential decay rate lambda in s^-1 (higher = snappier settle). Default 14. */
  lambda?: number;
  min?: number;
  max?: number;
  settleEpsilon?: number;
  reducedMotion?: boolean;
}

export interface SpringScrollState {
  position: number;
  velocity: number;
  target: number;
  active: boolean;
}

export interface SpringStepOptions {
  /** Frame delta in milliseconds (clamped to [0, 64]ms). */
  dtMs: number;
  /** Angular frequency omega in rad/s (stiffness = omega^2, critical damping = 2*omega). */
  omega?: number;
  min?: number;
  max?: number;
  positionEpsilon?: number;
  velocityEpsilon?: number;
  reducedMotion?: boolean;
}

export interface VerticalDimInput {
  pageTop: number;
  pageHeight: number;
  viewportTop: number;
  viewportHeight: number;
  dimEnabled: boolean;
  dimLevel: number;
  focalFraction?: number;
  focalBandHalfFraction?: number;
  fadeRangeFraction?: number;
}

export interface HorizontalDimInput {
  /** Signed or unsigned screen-space px offset from viewport center to slide center. */
  offsetFromCenterPx: number;
  /** Stride/width in px representing one full slide away from center. */
  stridePx: number;
  dimEnabled: boolean;
  dimLevel: number;
  deadzoneFraction?: number;
  fadeRangeFraction?: number;
}

export interface DynamicDimResult {
  /** Continuous normalized distance from the focal band in [0, 1]. */
  normalizedDistance: number;
  /** Continuous brightness multiplier in [0.15, 1.0]. */
  brightness: number;
  /** Equivalent GPU-composited black overlay scrim opacity in [0, 0.85] (= 1 - brightness). */
  overlayOpacity: number;
}

function finiteOrZero(n: number): number {
  return Number.isFinite(n) ? n : 0;
}

function clamp(v: number, min: number, max: number): number {
  if (min > max) return min;
  return v < min ? min : v > max ? max : v;
}

/**
 * Normalizes raw browser `WheelEvent` deltas across `DOM_DELTA_PIXEL` (0),
 * `DOM_DELTA_LINE` (1), and `DOM_DELTA_PAGE` (2), and classifies high-precision
 * continuous trackpad gestures vs discrete mouse-wheel detents.
 */
export function normalizeWheelDelta(input: WheelDeltaInput): NormalizedWheelDelta {
  const rawX = finiteOrZero(input.deltaX);
  const rawY = finiteOrZero(input.deltaY);
  const mode = input.deltaMode;

  if (mode === WHEEL_DELTA_LINE) {
    const linePx = Math.max(8, finiteOrZero(input.lineHeightPx ?? 40) || 40);
    return {
      dx: rawX * linePx,
      dy: rawY * linePx,
      isTrackpad: false,
    };
  }

  if (mode === WHEEL_DELTA_PAGE) {
    const vpW = Math.max(240, finiteOrZero(input.viewportWidth ?? 1280) || 1280);
    const vpH = Math.max(200, finiteOrZero(input.viewportHeight ?? 800) || 800);
    return {
      dx: rawX * vpW * 0.85,
      dy: rawY * vpH * 0.85,
      isTrackpad: false,
    };
  }

  // DOM_DELTA_PIXEL (0)
  const absX = Math.abs(rawX);
  const absY = Math.abs(rawY);
  const maxAbs = Math.max(absX, absY);
  const hasFractional =
    (absY > 0 && !Number.isInteger(rawY)) || (absX > 0 && !Number.isInteger(rawX));
  const isSmallPixel = maxAbs > 0 && maxAbs < 40;
  const isDiagonalTouchpad = absX > 0 && absY > 0 && maxAbs < 60;

  return {
    dx: rawX,
    dy: rawY,
    isTrackpad: hasFractional || isSmallPixel || isDiagonalTouchpad,
  };
}

/**
 * Maps a normalized wheel delta to signed reading progression in Horizontal mode:
 * - Positive = advance forward (Next page/group, +1)
 * - Negative = go backward (Previous page/group, -1)
 *
 * Vertical wheel (`|dy| >= |dx|`) always maps scrolling down (`dy > 0`) to forward (+).
 * Horizontal wheel/trackpad (`|dx| > |dy|`) respects reading direction (LTR vs RTL).
 */
export function resolveHorizontalWheelProgress(
  delta: Pick<NormalizedWheelDelta, "dx" | "dy">,
  direction: HorizontalReadingDirection
): number {
  const dx = finiteOrZero(delta.dx);
  const dy = finiteOrZero(delta.dy);
  if (Math.abs(dy) >= Math.abs(dx)) {
    return dy;
  }
  return direction === "rtl" ? -dx : dx;
}

/**
 * Maps horizontal-mode keyboard navigation keys to a reading step (`1` = next, `-1` = prev, `0` = none),
 * strictly honoring LTR vs RTL for `ArrowLeft` / `ArrowRight`.
 */
export function resolveHorizontalKeyStep(
  key: string,
  direction: HorizontalReadingDirection,
  shiftKey = false
): -1 | 0 | 1 {
  if (key === "ArrowLeft") {
    return direction === "rtl" ? 1 : -1;
  }
  if (key === "ArrowRight") {
    return direction === "rtl" ? -1 : 1;
  }
  if (key === "PageDown") {
    return 1;
  }
  if (key === "PageUp") {
    return -1;
  }
  if (key === " ") {
    return shiftKey ? -1 : 1;
  }
  return 0;
}

/**
 * Maps user navigation speed (`1..=10`) to frame-rate-independent exponential decay
 * rate `lambda` (s^-1) for vertical smooth scrolling.
 */
export function computeScrollDecayLambda(navigationSpeed: number, isTrackpad = false): number {
  const s = clamp(Math.round(finiteOrZero(navigationSpeed) || 5), 1, 10);
  const baseLambda = 10.5 + (s - 1) * 1.1;
  return isTrackpad ? Math.max(28, baseLambda * 2.0) : baseLambda;
}

/**
 * Maps user navigation speed (`1..=10`) to critically-damped spring angular frequency
 * `omega` (rad/s) for horizontal slide transitions.
 */
export function computeHorizontalSpringOmega(navigationSpeed: number): number {
  const s = clamp(Math.round(finiteOrZero(navigationSpeed) || 5), 1, 10);
  return 13.5 + (s - 1) * 1.15;
}

/**
 * Accumulates a scroll delta onto the current decay state, clamping cleanly within
 * `[min, max]` and optional max lookahead lead (`maxLeadPx`) to prevent runaway coasting.
 */
export function accumulateScrollTarget(
  state: DecayScrollState,
  deltaPx: number,
  min: number,
  max: number,
  opts: { maxLeadPx?: number; reducedMotion?: boolean; settleEpsilon?: number } = {}
): DecayScrollState {
  const safeMin = Math.min(min, max);
  const safeMax = Math.max(min, max);
  const eps = Math.max(0.05, opts.settleEpsilon ?? 0.5);
  const current = clamp(finiteOrZero(state.current), safeMin, safeMax);
  const base = state.active ? clamp(finiteOrZero(state.target), safeMin, safeMax) : current;

  let rawTarget = base + finiteOrZero(deltaPx);
  if (opts.maxLeadPx !== undefined && opts.maxLeadPx > 0) {
    const lead = Math.max(opts.maxLeadPx, Math.abs(deltaPx));
    rawTarget = clamp(rawTarget, current - lead, current + lead);
  }
  const target = clamp(rawTarget, safeMin, safeMax);

  if (opts.reducedMotion || Math.abs(target - current) <= eps) {
    return {
      current: target,
      target,
      active: false,
    };
  }

  return {
    current,
    target,
    active: true,
  };
}

/**
 * Advances exponential-decay scroll state by `dtMs` using exact continuous-time
 * decay `1 - exp(-lambda * dt)` so 60Hz, 120Hz, 144Hz, and 240Hz produce identical trajectories.
 */
export function stepExponentialDecay(
  state: DecayScrollState,
  opts: DecayStepOptions
): DecayScrollState {
  const hasMin = opts.min !== undefined;
  const hasMax = opts.max !== undefined;
  const min = hasMin ? opts.min! : Number.NEGATIVE_INFINITY;
  const max = hasMax ? opts.max! : Number.POSITIVE_INFINITY;
  const eps = Math.max(0.05, opts.settleEpsilon ?? 0.5);

  const target = clamp(finiteOrZero(state.target), min, max);
  const current = clamp(finiteOrZero(state.current), min, max);

  if (opts.reducedMotion) {
    return { current: target, target, active: false };
  }

  const diff = target - current;
  if (Math.abs(diff) <= eps) {
    return { current: target, target, active: false };
  }

  const dtSec = clamp(finiteOrZero(opts.dtMs), 0, 64) / 1000;
  if (dtSec <= 0) {
    return { current, target, active: true };
  }

  const lambda = Math.max(1, finiteOrZero(opts.lambda ?? 14) || 14);
  const alpha = 1 - Math.exp(-lambda * dtSec);
  const next = clamp(current + diff * alpha, min, max);

  if (Math.abs(target - next) <= eps) {
    return { current: target, target, active: false };
  }

  return {
    current: next,
    target,
    active: true,
  };
}

/**
 * Exact closed-form critically-damped harmonic spring integrator (`stiffness = omega^2`,
 * `damping = 2 * omega`). 100% frame-rate independent, zero overshoot from rest, and
 * preserves smooth C1 position + velocity continuity when interrupted mid-flight.
 */
export function stepCriticallyDampedSpring(
  state: SpringScrollState,
  opts: SpringStepOptions
): SpringScrollState {
  const min = opts.min ?? Number.NEGATIVE_INFINITY;
  const max = opts.max ?? Number.POSITIVE_INFINITY;
  const posEps = Math.max(0.05, opts.positionEpsilon ?? 0.4);
  const velEps = Math.max(0.1, opts.velocityEpsilon ?? 2.0);

  const target = clamp(finiteOrZero(state.target), min, max);
  const position = clamp(finiteOrZero(state.position), min, max);
  const velocity = finiteOrZero(state.velocity);

  if (opts.reducedMotion) {
    return { position: target, velocity: 0, target, active: false };
  }

  const dtSec = clamp(finiteOrZero(opts.dtMs), 0, 64) / 1000;
  if (dtSec <= 0) {
    const active = Math.abs(target - position) > posEps || Math.abs(velocity) > velEps;
    return { position, velocity, target, active };
  }

  const omega = Math.max(1, finiteOrZero(opts.omega ?? 18) || 18);
  const disp = position - target;
  const exp = Math.exp(-omega * dtSec);
  const c2 = velocity + omega * disp;

  let nextPos = target + (disp + c2 * dtSec) * exp;
  let nextVel = (velocity - omega * c2 * dtSec) * exp;

  if (nextPos < min) {
    nextPos = min;
    nextVel = 0;
  } else if (nextPos > max) {
    nextPos = max;
    nextVel = 0;
  }

  if (Math.abs(target - nextPos) <= posEps && Math.abs(nextVel) <= velEps) {
    return { position: target, velocity: 0, target, active: false };
  }

  return {
    position: nextPos,
    velocity: nextVel,
    target,
    active: true,
  };
}

/** Cubic Hermite smoothstep clamped to [0, 1] (`3t^2 - 2t^3`, C1 continuous with zero edge slope). */
export function smoothstep01(t: number): number {
  const x = clamp(finiteOrZero(t), 0, 1);
  return x * x * (3 - 2 * x);
}

/**
 * Computes continuous brightness & equivalent GPU-composited scrim opacity for a vertical
 * reader page based on its interval distance to the viewport's central reading focal band.
 *
 * - Intersecting the focal band -> `brightness = 1.0`, `overlayOpacity = 0.0` (including tall webtoons).
 * - Moving outside the focal band -> smoothly darkens along C1 cubic smoothstep toward
 *   `minBrightness = 1 - (dimLevel / 100) * 0.85` with zero abrupt snapping.
 */
export function computeVerticalDynamicDim(input: VerticalDimInput): DynamicDimResult {
  if (!input.dimEnabled || input.dimLevel <= 0 || input.viewportHeight <= 0) {
    return { normalizedDistance: 0, brightness: 1, overlayOpacity: 0 };
  }

  const focalFrac = clamp(input.focalFraction ?? 0.45, 0.1, 0.9);
  const bandHalfFrac = clamp(input.focalBandHalfFraction ?? 0.06, 0, 0.3);
  const fadeRangeFrac = clamp(input.fadeRangeFraction ?? 0.36, 0.08, 1.0);

  const focalY = input.viewportTop + input.viewportHeight * focalFrac;
  const bandHalf = input.viewportHeight * bandHalfFrac;
  const bandTop = focalY - bandHalf;
  const bandBottom = focalY + bandHalf;

  const pageTop = finiteOrZero(input.pageTop);
  const pageBottom = pageTop + Math.max(0, finiteOrZero(input.pageHeight));

  let distPx = 0;
  if (pageTop > bandBottom) {
    distPx = pageTop - bandBottom;
  } else if (pageBottom < bandTop) {
    distPx = bandTop - pageBottom;
  }

  const fadeRangePx = Math.max(80, input.viewportHeight * fadeRangeFrac);
  const normalizedDistance = clamp(distPx / fadeRangePx, 0, 1);
  const maxDim = (clamp(input.dimLevel, 0, 100) / 100) * 0.85;
  const overlayOpacity = Number((maxDim * smoothstep01(normalizedDistance)).toFixed(4));
  const brightness = Number((1 - overlayOpacity).toFixed(4));

  return {
    normalizedDistance: Number(normalizedDistance.toFixed(4)),
    brightness,
    overlayOpacity,
  };
}

/**
 * Computes continuous brightness & scrim opacity for a horizontal slide based on its
 * live screen-space offset from viewport center.
 */
export function computeHorizontalDynamicDim(input: HorizontalDimInput): DynamicDimResult {
  if (!input.dimEnabled || input.dimLevel <= 0 || input.stridePx <= 0) {
    return { normalizedDistance: 0, brightness: 1, overlayOpacity: 0 };
  }

  const absOffset = Math.abs(finiteOrZero(input.offsetFromCenterPx));
  const stride = Math.max(1, finiteOrZero(input.stridePx));
  const deadzone = stride * clamp(input.deadzoneFraction ?? 0.04, 0, 0.25);
  const fadeRange = Math.max(1, stride * clamp(input.fadeRangeFraction ?? 0.82, 0.1, 1.5));

  const normalizedDistance = clamp((absOffset - deadzone) / fadeRange, 0, 1);
  const maxDim = (clamp(input.dimLevel, 0, 100) / 100) * 0.85;
  const overlayOpacity = Number((maxDim * smoothstep01(normalizedDistance)).toFixed(4));
  const brightness = Number((1 - overlayOpacity).toFixed(4));

  return {
    normalizedDistance: Number(normalizedDistance.toFixed(4)),
    brightness,
    overlayOpacity,
  };
}

export interface VerticalSmoothScrollerHooks {
  getPosition: () => number;
  getBounds: () => { min: number; max: number };
  applyPosition: (pos: number) => void;
  isReducedMotion?: () => boolean;
  isBlocked?: () => boolean;
  onSettled?: () => void;
  raf?: (cb: (ts: number) => void) => number;
  cancelRaf?: (id: number) => void;
  now?: () => number;
}

export interface VerticalSmoothScroller {
  scrollBy: (
    deltaPx: number,
    opts?: { lambda?: number; maxLeadPx?: number; reducedMotion?: boolean }
  ) => void;
  scrollTo: (
    targetPos: number,
    opts?: { lambda?: number; reducedMotion?: boolean }
  ) => void;
  /** Detects external scrollbar jumps (e.g., scrollbar thumb drag) and cancels animation cleanly. */
  notifyExternalScroll: (observedPos: number) => boolean;
  cancel: () => void;
  isActive: () => boolean;
  getState: () => DecayScrollState;
}

/**
 * Stateful rAF vertical smooth-scroll controller built on `stepExponentialDecay`.
 * Automatically cancels on external scrollbar jumps, resize anchor locks (`isBlocked`),
 * or explicit `cancel()`, and falls back to instant single-step movement under reduced motion.
 */
export function createVerticalSmoothScroller(
  hooks: VerticalSmoothScrollerHooks
): VerticalSmoothScroller {
  const scheduleRaf =
    hooks.raf ??
    ((cb: (ts: number) => void) =>
      typeof window !== "undefined" ? window.requestAnimationFrame(cb) : 0);
  const clearRaf =
    hooks.cancelRaf ??
    ((id: number) => {
      if (typeof window !== "undefined") window.cancelAnimationFrame(id);
    });
  const getNow =
    hooks.now ??
    (() => (typeof performance !== "undefined" ? performance.now() : Date.now()));

  let rafId: number | null = null;
  let lastTs = 0;
  let activeLambda = 14;
  let lastAppliedPos: number | null = null;
  let applyingNow = false;
  let state: DecayScrollState = { current: 0, target: 0, active: false };

  const stopLoop = () => {
    if (rafId !== null) {
      clearRaf(rafId);
      rafId = null;
    }
    state = { ...state, active: false };
    lastAppliedPos = null;
  };

  const writePosition = (pos: number) => {
    applyingNow = true;
    try {
      hooks.applyPosition(pos);
      lastAppliedPos = hooks.getPosition();
    } finally {
      applyingNow = false;
    }
  };

  const tick = (ts: number) => {
    rafId = null;
    if (!state.active || hooks.isBlocked?.()) {
      stopLoop();
      return;
    }

    const observed = hooks.getPosition();
    if (lastAppliedPos !== null && Math.abs(observed - lastAppliedPos) > 2.5) {
      // External scrollbar jump or user drag moved scrollTop out from under us -> cancel cleanly.
      state = { current: observed, target: observed, active: false };
      lastAppliedPos = null;
      return;
    }

    const dtMs = lastTs > 0 ? Math.max(0, ts - lastTs) : 16.67;
    lastTs = ts;

    const bounds = hooks.getBounds();
    const reduced = Boolean(hooks.isReducedMotion?.());
    const next = stepExponentialDecay(
      { current: state.current, target: state.target, active: true },
      {
        dtMs,
        lambda: activeLambda,
        min: bounds.min,
        max: bounds.max,
        settleEpsilon: 0.5,
        reducedMotion: reduced,
      }
    );

    state = next;
    writePosition(next.current);

    if (next.active) {
      rafId = scheduleRaf(tick);
    } else {
      lastAppliedPos = null;
      hooks.onSettled?.();
    }
  };

  const ensureRunning = () => {
    if (rafId !== null) return;
    lastTs = getNow();
    rafId = scheduleRaf(tick);
  };

  return {
    scrollBy(deltaPx, opts = {}) {
      if (hooks.isBlocked?.()) {
        stopLoop();
        return;
      }
      const bounds = hooks.getBounds();
      const observed = hooks.getPosition();
      const baseState: DecayScrollState = state.active
        ? { ...state }
        : { current: observed, target: observed, active: false };

      const reduced = opts.reducedMotion ?? Boolean(hooks.isReducedMotion?.());
      const next = accumulateScrollTarget(baseState, deltaPx, bounds.min, bounds.max, {
        maxLeadPx: opts.maxLeadPx,
        reducedMotion: reduced,
      });

      if (opts.lambda !== undefined && Number.isFinite(opts.lambda)) {
        activeLambda = Math.max(1, opts.lambda);
      }

      state = next;
      if (!next.active) {
        stopLoop();
        writePosition(next.target);
        hooks.onSettled?.();
        return;
      }

      if (lastAppliedPos === null) {
        lastAppliedPos = observed;
      }
      ensureRunning();
    },

    scrollTo(targetPos, opts = {}) {
      if (hooks.isBlocked?.()) {
        stopLoop();
        return;
      }
      const bounds = hooks.getBounds();
      const observed = hooks.getPosition();
      const clampedTarget = clamp(finiteOrZero(targetPos), bounds.min, bounds.max);
      const reduced = opts.reducedMotion ?? Boolean(hooks.isReducedMotion?.());

      if (opts.lambda !== undefined && Number.isFinite(opts.lambda)) {
        activeLambda = Math.max(1, opts.lambda);
      }

      if (reduced || Math.abs(clampedTarget - observed) <= 0.5) {
        stopLoop();
        state = { current: clampedTarget, target: clampedTarget, active: false };
        writePosition(clampedTarget);
        hooks.onSettled?.();
        return;
      }

      state = {
        current: state.active ? state.current : observed,
        target: clampedTarget,
        active: true,
      };
      if (lastAppliedPos === null) {
        lastAppliedPos = observed;
      }
      ensureRunning();
    },

    notifyExternalScroll(observedPos) {
      if (applyingNow || !state.active) return false;
      if (lastAppliedPos !== null && Math.abs(observedPos - lastAppliedPos) > 2.5) {
        stopLoop();
        state = { current: observedPos, target: observedPos, active: false };
        return true;
      }
      return false;
    },

    cancel() {
      const pos = hooks.getPosition();
      stopLoop();
      state = { current: pos, target: pos, active: false };
    },

    isActive() {
      return state.active && rafId !== null;
    },

    getState() {
      return { ...state };
    },
  };
}

export interface HorizontalSpringTrackHooks {
  onFrame: (position: number, active: boolean) => void;
  isReducedMotion?: () => boolean;
  isBlocked?: () => boolean;
  raf?: (cb: (ts: number) => void) => number;
  cancelRaf?: (id: number) => void;
  now?: () => number;
}

export interface HorizontalSpringTrack {
  animateTo: (
    targetX: number,
    opts?: { omega?: number; reducedMotion?: boolean; immediate?: boolean }
  ) => void;
  snapTo: (x: number) => void;
  cancel: () => void;
  isActive: () => boolean;
  getState: () => SpringScrollState;
}

/**
 * Stateful rAF horizontal track spring controller built on `stepCriticallyDampedSpring`.
 * Drives GPU `translate3d(x, 0, 0)` smoothly across wheel/keyboard/drag transitions with
 * instant interruption and zero-drift snapping on resize/chapter switch/reduced motion.
 */
export function createHorizontalSpringTrack(
  hooks: HorizontalSpringTrackHooks
): HorizontalSpringTrack {
  const scheduleRaf =
    hooks.raf ??
    ((cb: (ts: number) => void) =>
      typeof window !== "undefined" ? window.requestAnimationFrame(cb) : 0);
  const clearRaf =
    hooks.cancelRaf ??
    ((id: number) => {
      if (typeof window !== "undefined") window.cancelAnimationFrame(id);
    });
  const getNow =
    hooks.now ??
    (() => (typeof performance !== "undefined" ? performance.now() : Date.now()));

  let rafId: number | null = null;
  let lastTs = 0;
  let activeOmega = 18;
  let state: SpringScrollState = { position: 0, velocity: 0, target: 0, active: false };

  const stopRaf = () => {
    if (rafId !== null) {
      clearRaf(rafId);
      rafId = null;
    }
  };

  const tick = (ts: number) => {
    rafId = null;
    if (!state.active || hooks.isBlocked?.()) {
      stopRaf();
      state = { ...state, velocity: 0, active: false };
      hooks.onFrame(state.position, false);
      return;
    }

    const dtMs = lastTs > 0 ? Math.max(0, ts - lastTs) : 16.67;
    lastTs = ts;

    const reduced = Boolean(hooks.isReducedMotion?.());
    const next = stepCriticallyDampedSpring(state, {
      dtMs,
      omega: activeOmega,
      reducedMotion: reduced,
    });

    state = next;
    hooks.onFrame(next.position, next.active);

    if (next.active) {
      rafId = scheduleRaf(tick);
    }
  };

  return {
    animateTo(targetX, opts = {}) {
      const target = finiteOrZero(targetX);
      const reduced = opts.reducedMotion ?? Boolean(hooks.isReducedMotion?.());
      if (opts.omega !== undefined && Number.isFinite(opts.omega)) {
        activeOmega = Math.max(1, opts.omega);
      }

      if (opts.immediate || reduced || hooks.isBlocked?.()) {
        stopRaf();
        state = { position: target, velocity: 0, target, active: false };
        hooks.onFrame(target, false);
        return;
      }

      if (Math.abs(target - state.position) <= 0.4 && Math.abs(state.velocity) <= 2.0) {
        stopRaf();
        state = { position: target, velocity: 0, target, active: false };
        hooks.onFrame(target, false);
        return;
      }

      state = {
        position: state.position,
        velocity: state.velocity,
        target,
        active: true,
      };
      if (rafId === null) {
        lastTs = getNow();
        rafId = scheduleRaf(tick);
      }
    },

    snapTo(x) {
      const safeX = finiteOrZero(x);
      stopRaf();
      state = { position: safeX, velocity: 0, target: safeX, active: false };
      hooks.onFrame(safeX, false);
    },

    cancel() {
      stopRaf();
      state = { ...state, velocity: 0, target: state.position, active: false };
    },

    isActive() {
      return state.active && rafId !== null;
    },

    getState() {
      return { ...state };
    },
  };
}
