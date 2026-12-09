/**
 * Pure, frame-rate-independent motion physics & optical-effect math for the Flex Share Card:
 * - Real damped harmonic spring integrator with C1-continuous mid-flight interruption
 * - Shared-element FLIP morph transform + scale-compensated border-radius interpolation
 * - Synchronized underlying details view scale (`1.0 -> 0.95`) & scrim dim (`0 -> 0.48`)
 * - Interactive 3D tilt (mobile gyroscope with dynamic neutral calibration + PC pointer parallax)
 * - GPU-composited specular glare sweep & angle-reactive RGB chromatic aberration
 *
 * Strictly DOM-free and side-effect-free for deterministic Node testing and 60–120fps execution.
 */

export interface SpringState {
  value: number;
  velocity: number;
}

export interface SpringStepResult extends SpringState {
  settled: boolean;
}

export interface SpringConfig {
  stiffness: number;
  damping: number;
  precision?: number;
  velocityPrecision?: number;
}

export interface RectLike {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface FlipMorphFrame {
  dx: number;
  dy: number;
  scaleX: number;
  scaleY: number;
  visualRadiusPx: number;
  borderRadiusX: number;
  borderRadiusY: number;
  shellOpacity: number;
  chromeOpacity: number;
  transformCss: string;
  borderRadiusCss: string;
  isIdentity: boolean;
}

export interface SlideUpFrame {
  translateY: number;
  shellOpacity: number;
  chromeOpacity: number;
  transformCss: string;
  isIdentity: boolean;
}

export interface UnderlyingDetailsState {
  progress: number;
  scale: number;
  scrimOpacity: number;
  borderRadiusPx: number;
  active: boolean;
  transformCss: string;
}

export interface TiltAngles {
  rotateX: number;
  rotateY: number;
  normX: number;
  normY: number;
}

export interface GyroSample {
  /** Front-to-back tilt in degrees (`[-180, 180]`), null when sensor unavailable. */
  beta: number | null;
  /** Left-to-right tilt in degrees (`[-90, 90]`), null when sensor unavailable. */
  gamma: number | null;
  /** Screen orientation angle in degrees (`0`, `90`, `180`, `270` / `-90`). */
  orientationAngle?: number;
}

export interface GyroTiltState extends TiltAngles {
  calibrated: boolean;
  baselineBeta: number;
  baselineGamma: number;
}

export interface GyroTiltOptions {
  maxDeg?: number;
  /** Physical wrist deflection in degrees required to reach full `maxDeg` tilt. */
  sensitivityDeg?: number;
  /** Slow neutral-baseline re-centering speed in 1/seconds. */
  baselineDriftRate?: number;
  /** Low-pass smoothing bandwidth in Hz. */
  smoothingHz?: number;
}

export interface SpecularGlareState {
  translateXPct: number;
  translateYPct: number;
  lightXNorm: number;
  lightYNorm: number;
  intensity: number;
  opacity: number;
  transformCss: string;
}

export interface ChromaticAberrationState {
  magnitude: number;
  strength: number;
  redOffsetX: number;
  redOffsetY: number;
  cyanOffsetX: number;
  cyanOffsetY: number;
  edgeOpacity: number;
  titleRedOffsetX: number;
  titleRedOffsetY: number;
  titleCyanOffsetX: number;
  titleCyanOffsetY: number;
  titleOpacity: number;
  edgeRedTransformCss: string;
  edgeCyanTransformCss: string;
  titleRedTransformCss: string;
  titleCyanTransformCss: string;
}

/**
 * iOS-style interactive open/close morph spring (zeta ≈ 0.87: crisp, responsive, micro-settle).
 */
export const FLEX_MORPH_SPRING: Readonly<Required<SpringConfig>> = Object.freeze({
  stiffness: 340,
  damping: 32,
  precision: 0.0008,
  velocityPrecision: 0.0025,
});

/**
 * Smooth tactile 3D tilt spring for pointer parallax & return-to-neutral settle.
 */
export const FLEX_TILT_SPRING: Readonly<Required<SpringConfig>> = Object.freeze({
  stiffness: 210,
  damping: 24,
  precision: 0.015,
  velocityPrecision: 0.05,
});

export const FLEX_TILT_MAX_DEG = 10;
export const FLEX_TILT_PERSPECTIVE_PX = 960;
export const FLEX_UNDERLYING_MIN_SCALE = 0.95;
export const FLEX_UNDERLYING_MAX_SCRIM_OPACITY = 0.48;
export const FLEX_UNDERLYING_MAX_RADIUS_PX = 16;

const MAX_INTEGRATION_DT_SEC = 0.064;
const MAX_SUBSTEP_SEC = 1 / 240;

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  const clamped = Math.max(min, Math.min(max, value));
  return clamped === 0 ? 0 : clamped;
}

function cleanZero(value: number): number {
  return value === 0 ? 0 : value;
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  if (edge1 <= edge0) return x >= edge1 ? 1 : 0;
  const t = clamp((x - edge0) / (edge1 - edge0), 0, 1);
  return t * t * (3 - 2 * t);
}

function wrapAngleDeltaDeg(delta: number): number {
  let wrapped = ((delta + 180) % 360 + 360) % 360 - 180;
  if (wrapped === -180 && delta > 0) wrapped = 180;
  return wrapped;
}

/**
 * Advances a real damped harmonic spring (`F = k * (target - x) - c * v`) by `dt` seconds
 * using sub-stepped semi-implicit (symplectic) Euler integration.
 *
 * Unconditionally stable across 60Hz–240Hz displays and preserves exact position & velocity
 * continuously when `target` is reversed mid-flight.
 */
export function stepSpring(
  state: Readonly<SpringState>,
  target: number,
  dt: number,
  stiffness = FLEX_MORPH_SPRING.stiffness,
  damping = FLEX_MORPH_SPRING.damping,
  precision = FLEX_MORPH_SPRING.precision,
  velocityPrecision = FLEX_MORPH_SPRING.velocityPrecision
): SpringStepResult {
  const safeValue = Number.isFinite(state.value) ? state.value : target;
  const safeVelocity = Number.isFinite(state.velocity) ? state.velocity : 0;
  const safeTarget = Number.isFinite(target) ? target : 0;
  const k = Math.max(1, Number.isFinite(stiffness) ? stiffness : FLEX_MORPH_SPRING.stiffness);
  const c = Math.max(0.1, Number.isFinite(damping) ? damping : FLEX_MORPH_SPRING.damping);
  const posTol = Math.max(1e-6, precision);
  const velTol = Math.max(1e-6, velocityPrecision);

  if (!Number.isFinite(dt) || dt <= 0) {
    const settled =
      Math.abs(safeTarget - safeValue) <= posTol && Math.abs(safeVelocity) <= velTol;
    return {
      value: settled ? safeTarget : safeValue,
      velocity: settled ? 0 : safeVelocity,
      settled,
    };
  }

  const clampedDt = Math.min(dt, MAX_INTEGRATION_DT_SEC);
  const substeps = Math.max(1, Math.ceil(clampedDt / MAX_SUBSTEP_SEC));
  const h = clampedDt / substeps;

  let value = safeValue;
  let velocity = safeVelocity;

  for (let i = 0; i < substeps; i += 1) {
    const accel = k * (safeTarget - value) - c * velocity;
    velocity += accel * h;
    value += velocity * h;
  }

  if (Math.abs(safeTarget - value) <= posTol && Math.abs(velocity) <= velTol) {
    return { value: safeTarget, velocity: 0, settled: true };
  }

  return { value, velocity, settled: false };
}

/**
 * Computes exact GPU-composited FLIP `translate3d(dx, dy, 0) scale(sx, sy)` and scale-compensated
 * elliptical `border-radius: rx / ry` interpolating from `anchorRect` (`progress = 0`) to
 * `targetRect` (`progress = 1`), assuming `transform-origin: center center`.
 */
export function computeFlipMorphTransform(
  anchorRect: RectLike | null | undefined,
  targetRect: RectLike | null | undefined,
  progress: number,
  anchorRadius = 12,
  targetRadius = 16
): FlipMorphFrame {
  const p = Number.isFinite(progress) ? progress : 1;
  const clampedP = clamp(p, 0, 1);
  const inv = 1 - p;

  const hasValidTarget =
    targetRect !== null &&
    targetRect !== undefined &&
    Number.isFinite(targetRect.width) &&
    Number.isFinite(targetRect.height) &&
    targetRect.width > 0 &&
    targetRect.height > 0;

  const hasValidAnchor =
    hasValidTarget &&
    anchorRect !== null &&
    anchorRect !== undefined &&
    Number.isFinite(anchorRect.width) &&
    Number.isFinite(anchorRect.height) &&
    anchorRect.width > 0 &&
    anchorRect.height > 0;

  let dx: number;
  let dy: number;
  let scaleX: number;
  let scaleY: number;

  if (hasValidAnchor && anchorRect && targetRect) {
    const anchorCenterX = anchorRect.left + anchorRect.width * 0.5;
    const anchorCenterY = anchorRect.top + anchorRect.height * 0.5;
    const targetCenterX = targetRect.left + targetRect.width * 0.5;
    const targetCenterY = targetRect.top + targetRect.height * 0.5;

    const fullDx = anchorCenterX - targetCenterX;
    const fullDy = anchorCenterY - targetCenterY;
    const anchorScaleX = clamp(anchorRect.width / targetRect.width, 0.05, 4);
    const anchorScaleY = clamp(anchorRect.height / targetRect.height, 0.05, 4);

    dx = fullDx * inv;
    dy = fullDy * inv;
    scaleX = Math.max(0.05, anchorScaleX + (1 - anchorScaleX) * p);
    scaleY = Math.max(0.05, anchorScaleY + (1 - anchorScaleY) * p);
  } else {
    // Graceful iOS-style vertical spring lift fallback when no anchor rect is available.
    dx = 0;
    dy = 38 * inv;
    const s = Math.max(0.05, 0.92 + 0.08 * p);
    scaleX = s;
    scaleY = s;
  }

  const safeAnchorR = Math.max(0, Number.isFinite(anchorRadius) ? anchorRadius : 12);
  const safeTargetR = Math.max(0, Number.isFinite(targetRadius) ? targetRadius : 16);
  const visualRadiusPx = safeAnchorR + (safeTargetR - safeAnchorR) * clampedP;
  const borderRadiusX = visualRadiusPx / Math.max(0.05, scaleX);
  const borderRadiusY = visualRadiusPx / Math.max(0.05, scaleY);

  const shellOpacity = clamp(clampedP * 3.2, 0, 1);
  const chromeOpacity = smoothstep(0.14, 0.78, clampedP);

  const isIdentity =
    Math.abs(p - 1) <= 1e-4 &&
    Math.abs(dx) <= 0.05 &&
    Math.abs(dy) <= 0.05 &&
    Math.abs(scaleX - 1) <= 1e-4 &&
    Math.abs(scaleY - 1) <= 1e-4;

  const transformCss = isIdentity
    ? "translate3d(0px, 0px, 0) scale(1, 1)"
    : `translate3d(${dx.toFixed(3)}px, ${dy.toFixed(3)}px, 0) scale(${scaleX.toFixed(5)}, ${scaleY.toFixed(5)})`;

  const borderRadiusCss = `${borderRadiusX.toFixed(2)}px / ${borderRadiusY.toFixed(2)}px`;

  return {
    dx: isIdentity ? 0 : dx,
    dy: isIdentity ? 0 : dy,
    scaleX: isIdentity ? 1 : scaleX,
    scaleY: isIdentity ? 1 : scaleY,
    visualRadiusPx,
    borderRadiusX,
    borderRadiusY,
    shellOpacity,
    chromeOpacity,
    transformCss,
    borderRadiusCss,
    isIdentity,
  };
}

/**
 * Computes GPU-composited upward slide-in transform (`translate3d(0, dy, 0)`) from `progress = 0`
 * (off-screen below by `travelPx`) to `progress = 1` (settled at `0px`).
 */
export function computeSlideUpTransform(progress: number, travelPx = 560): SlideUpFrame {
  const p = Number.isFinite(progress) ? progress : 1;
  const clampedP = clamp(p, 0, 1);
  const safeTravel = Math.max(48, Number.isFinite(travelPx) ? travelPx : 560);
  const translateY = Math.max(-24, (1 - p) * safeTravel);
  const shellOpacity = clamp(clampedP * 2.4, 0, 1);
  const chromeOpacity = smoothstep(0.12, 0.72, clampedP);
  const isIdentity = Math.abs(p - 1) <= 1e-4 && Math.abs(translateY) <= 0.25;

  return {
    translateY: isIdentity ? 0 : translateY,
    shellOpacity: isIdentity ? 1 : shellOpacity,
    chromeOpacity: isIdentity ? 1 : chromeOpacity,
    transformCss: isIdentity
      ? "translate3d(0px, 0px, 0)"
      : `translate3d(0px, ${translateY.toFixed(2)}px, 0)`,
    isIdentity,
  };
}

/**
 * Computes the underlying Manga details view depth transform (`scale(1 -> 0.95)`),
 * subtle iOS corner rounding (`0 -> 16px`), and dimmed scrim opacity (`0 -> 0.48`)
 * driven in exact lockstep with the Flex modal spring progress `p`.
 */
export function computeUnderlyingDetailsState(progress: number): UnderlyingDetailsState {
  const p = clamp(progress, 0, 1);
  const scale = 1 - (1 - FLEX_UNDERLYING_MIN_SCALE) * p;
  const scrimOpacity = FLEX_UNDERLYING_MAX_SCRIM_OPACITY * p;
  const borderRadiusPx = FLEX_UNDERLYING_MAX_RADIUS_PX * p;
  const active = p > 0.0005;

  return {
    progress: p,
    scale,
    scrimOpacity,
    borderRadiusPx,
    active,
    transformCss: active ? `scale(${scale.toFixed(5)})` : "",
  };
}

/**
 * Maps PC pointer coordinates over the card surface into normalized `[-1, 1]` axes
 * and clamped `[-maxDeg, +maxDeg]` CSS 3D `rotateX` / `rotateY` targets.
 */
export function computePointerTiltTarget(
  clientX: number,
  clientY: number,
  rect: RectLike | null | undefined,
  maxDeg = FLEX_TILT_MAX_DEG
): TiltAngles {
  if (!rect || !Number.isFinite(rect.width) || !Number.isFinite(rect.height) || rect.width <= 0 || rect.height <= 0) {
    return { rotateX: 0, rotateY: 0, normX: 0, normY: 0 };
  }

  const limit = Math.max(0, Number.isFinite(maxDeg) ? maxDeg : FLEX_TILT_MAX_DEG);
  const normX = clamp(((clientX - rect.left) / rect.width) * 2 - 1, -1, 1);
  const normY = clamp(((clientY - rect.top) / rect.height) * 2 - 1, -1, 1);

  return {
    rotateX: clamp(-normY * limit, -limit, limit),
    rotateY: clamp(normX * limit, -limit, limit),
    normX,
    normY,
  };
}

export function createGyroTiltState(): GyroTiltState {
  return {
    calibrated: false,
    baselineBeta: 0,
    baselineGamma: 0,
    rotateX: 0,
    rotateY: 0,
    normX: 0,
    normY: 0,
  };
}

/**
 * Updates mobile gyroscope tilt from a `DeviceOrientationEvent` reading with:
 * - Automatic neutral baseline calibration on first valid reading
 * - Gentle dynamic baseline re-centering for natural posture shifts
 * - Screen-orientation axis remapping (portrait / landscape)
 * - Smooth exponential low-pass damping & strict `±maxDeg` clamping
 */
export function stepGyroTilt(
  prev: Readonly<GyroTiltState>,
  sample: Readonly<GyroSample>,
  dt: number,
  options: GyroTiltOptions = {}
): GyroTiltState {
  if (
    sample.beta === null ||
    sample.gamma === null ||
    !Number.isFinite(sample.beta) ||
    !Number.isFinite(sample.gamma)
  ) {
    return { ...prev };
  }

  const maxDeg = Math.max(0, options.maxDeg ?? FLEX_TILT_MAX_DEG);
  const sensitivityDeg = Math.max(5, options.sensitivityDeg ?? 28);
  const baselineDriftRate = Math.max(0, options.baselineDriftRate ?? 0.28);
  const smoothingHz = Math.max(1, options.smoothingHz ?? 12);

  // Remap sensor axes into screen-relative pitch (beta) and roll (gamma).
  const angle = (((sample.orientationAngle ?? 0) % 360) + 360) % 360;
  let screenBeta = sample.beta;
  let screenGamma = sample.gamma;
  if (angle === 90) {
    screenBeta = -sample.gamma;
    screenGamma = sample.beta;
  } else if (angle === 270) {
    screenBeta = sample.gamma;
    screenGamma = -sample.beta;
  } else if (angle === 180) {
    screenBeta = -sample.beta;
    screenGamma = -sample.gamma;
  }

  if (!prev.calibrated) {
    return {
      calibrated: true,
      baselineBeta: screenBeta,
      baselineGamma: screenGamma,
      rotateX: 0,
      rotateY: 0,
      normX: 0,
      normY: 0,
    };
  }

  const clampedDt = clamp(Number.isFinite(dt) ? dt : 1 / 60, 0, MAX_INTEGRATION_DT_SEC);
  const rawDeltaBeta = wrapAngleDeltaDeg(screenBeta - prev.baselineBeta);
  const rawDeltaGamma = wrapAngleDeltaDeg(screenGamma - prev.baselineGamma);

  // Adaptive neutral baseline slowly follows posture changes without erasing active tilt.
  const driftFactor = clamp(1 - Math.exp(-clampedDt * baselineDriftRate), 0, 0.08);
  const nextBaselineBeta = prev.baselineBeta + rawDeltaBeta * driftFactor;
  const nextBaselineGamma = prev.baselineGamma + rawDeltaGamma * driftFactor;

  const deltaBeta = wrapAngleDeltaDeg(screenBeta - nextBaselineBeta);
  const deltaGamma = wrapAngleDeltaDeg(screenGamma - nextBaselineGamma);

  const targetNormX = clamp(deltaGamma / sensitivityDeg, -1, 1);
  const targetNormY = clamp(deltaBeta / sensitivityDeg, -1, 1);
  const targetRotateY = clamp(targetNormX * maxDeg, -maxDeg, maxDeg);
  const targetRotateX = clamp(-targetNormY * maxDeg, -maxDeg, maxDeg);

  const filterAlpha = clampedDt <= 0 ? 0 : 1 - Math.exp(-clampedDt * smoothingHz);
  const rotateX = clamp(prev.rotateX + (targetRotateX - prev.rotateX) * filterAlpha, -maxDeg, maxDeg);
  const rotateY = clamp(prev.rotateY + (targetRotateY - prev.rotateY) * filterAlpha, -maxDeg, maxDeg);

  return {
    calibrated: true,
    baselineBeta: nextBaselineBeta,
    baselineGamma: nextBaselineGamma,
    rotateX,
    rotateY,
    normX: maxDeg > 0 ? clamp(rotateY / maxDeg, -1, 1) : 0,
    normY: maxDeg > 0 ? clamp(-rotateX / maxDeg, -1, 1) : 0,
  };
}

/**
 * Formats the GPU-composited 3D card tilt transform string.
 * Returns `""` when effectively neutral so resting layers can drop `will-change`.
 */
export function formatCardTiltTransformCss(
  rotateX: number,
  rotateY: number,
  perspectivePx = FLEX_TILT_PERSPECTIVE_PX
): string {
  const rx = Number.isFinite(rotateX) ? rotateX : 0;
  const ry = Number.isFinite(rotateY) ? rotateY : 0;
  if (Math.abs(rx) < 0.02 && Math.abs(ry) < 0.02) {
    return "";
  }
  return `perspective(${Math.round(perspectivePx)}px) rotateX(${rx.toFixed(3)}deg) rotateY(${ry.toFixed(3)}deg)`;
}

/**
 * Computes GPU-composited specular glare sweep translation (`translate3d(tx%, ty%, 0)`) and opacity
 * driven by the live 3D tilt angle. Never mutates gradient strings per frame.
 */
export function computeSpecularGlare(
  tiltX: number,
  tiltY: number,
  maxDeg = FLEX_TILT_MAX_DEG,
  isLightBackground = false
): SpecularGlareState {
  const limit = Math.max(0.001, Number.isFinite(maxDeg) ? maxDeg : FLEX_TILT_MAX_DEG);
  const nx = clamp((Number.isFinite(tiltY) ? tiltY : 0) / limit, -1, 1);
  const ny = clamp(-(Number.isFinite(tiltX) ? tiltX : 0) / limit, -1, 1);
  const intensity = clamp(Math.hypot(nx, ny), 0, 1);

  // Specular highlight glides opposite to surface inclination like an overhead key light.
  const translateXPct = cleanZero(-nx * 36);
  const translateYPct = cleanZero(-ny * 36);
  const lightXNorm = clamp(0.5 - nx * 0.45, 0.05, 0.95);
  const lightYNorm = clamp(0.5 - ny * 0.45, 0.05, 0.95);
  const peakOpacity = isLightBackground ? 0.34 : 0.44;
  const opacity = intensity <= 0.02 ? 0 : clamp(intensity * peakOpacity, 0, peakOpacity);

  return {
    translateXPct,
    translateYPct,
    lightXNorm,
    lightYNorm,
    intensity,
    opacity,
    transformCss: `translate3d(${translateXPct.toFixed(2)}%, ${translateYPct.toFixed(2)}%, 0)`,
  };
}

/**
 * Computes subtle angle-reactive RGB chromatic aberration (symmetric red/cyan optical fringe)
 * for card edges and title typography using GPU-composited `translate3d` & `opacity`.
 * Zero shift and zero opacity at neutral rest (`0°`), strictly bounded for crisp legibility.
 */
export function computeChromaticAberration(
  tiltX: number,
  tiltY: number,
  maxDeg = FLEX_TILT_MAX_DEG
): ChromaticAberrationState {
  const limit = Math.max(0.001, Number.isFinite(maxDeg) ? maxDeg : FLEX_TILT_MAX_DEG);
  const nx = clamp((Number.isFinite(tiltY) ? tiltY : 0) / limit, -1, 1);
  const ny = clamp(-(Number.isFinite(tiltX) ? tiltX : 0) / limit, -1, 1);
  const rawMag = Math.hypot(nx, ny);
  const magnitude = clamp(rawMag, 0, 1);

  const deadzone = 0.04;
  const strength =
    magnitude <= deadzone ? 0 : Math.pow(clamp((magnitude - deadzone) / (1 - deadzone), 0, 1), 1.15);

  const dirX = rawMag > 1e-5 ? nx / rawMag : 0;
  const dirY = rawMag > 1e-5 ? ny / rawMag : 0;

  const maxEdgeShiftPx = 2.6;
  const maxTitleShiftPx = 1.5;

  const redOffsetX = cleanZero(dirX * strength * maxEdgeShiftPx);
  const redOffsetY = cleanZero(dirY * strength * maxEdgeShiftPx);
  const cyanOffsetX = cleanZero(-redOffsetX);
  const cyanOffsetY = cleanZero(-redOffsetY);
  const edgeOpacity = clamp(strength * 0.42, 0, 0.42);

  const titleRedOffsetX = cleanZero(dirX * strength * maxTitleShiftPx);
  const titleRedOffsetY = cleanZero(dirY * strength * maxTitleShiftPx);
  const titleCyanOffsetX = cleanZero(-titleRedOffsetX);
  const titleCyanOffsetY = cleanZero(-titleRedOffsetY);
  const titleOpacity = clamp(strength * 0.34, 0, 0.34);

  return {
    magnitude,
    strength,
    redOffsetX,
    redOffsetY,
    cyanOffsetX,
    cyanOffsetY,
    edgeOpacity,
    titleRedOffsetX,
    titleRedOffsetY,
    titleCyanOffsetX,
    titleCyanOffsetY,
    titleOpacity,
    edgeRedTransformCss: `translate3d(${redOffsetX.toFixed(3)}px, ${redOffsetY.toFixed(3)}px, 0)`,
    edgeCyanTransformCss: `translate3d(${cyanOffsetX.toFixed(3)}px, ${cyanOffsetY.toFixed(3)}px, 0)`,
    titleRedTransformCss: `translate3d(${titleRedOffsetX.toFixed(3)}px, ${titleRedOffsetY.toFixed(3)}px, 0)`,
    titleCyanTransformCss: `translate3d(${titleCyanOffsetX.toFixed(3)}px, ${titleCyanOffsetY.toFixed(3)}px, 0)`,
  };
}

// ---------------------------------------------------------------------------
// Dynamic Island 3-Pass Dual-Track Presentation Engine
// ---------------------------------------------------------------------------

export const DYNAMIC_ISLAND_SPEC = Object.freeze({
  perspectivePx: 760,
  perspectiveOriginXPct: 50,
  perspectiveOriginYPct: 65,
  squircleExponentN: 4,
  squircleRadiusRatio: 0.22,
  openDurationMs: 750,
  closeDurationMs: 600,
  closeUiCutoffMs: 33,
  glassRevealDurationMs: 180,
  snapDetachGapPx: 3.5,
  sminKOpenStartPx: 28,
  sminKPreSnapPx: 18,
  sminKCloseMinPx: 24,
  sminKCloseMaxPx: 34,
  maxRotateYOpenDeg: 36,
  maxRotateYCloseDeg: 42,
  maxRotateZDeg: -3.5,
  peakDeltaP: 0.55,
  openSprings: {
    pillHeight: { stiffness: 420, damping: 40, delayMs: 0 },
    cardX: { stiffness: 280, damping: 33, delayMs: 0 },
    cardWidth: { stiffness: 260, damping: 32, delayMs: 25 },
    cardY: { stiffness: 260, damping: 32, delayMs: 35 },
    cardHeight: { stiffness: 320, damping: 35, delayMs: 115 },
    cardFlip: { stiffness: 300, damping: 34, delayMs: 0 },
    saveSlide: { stiffness: 450, damping: 42, delayMs: 0 },
  },
  closeSprings: {
    cardHeight: { stiffness: 460, damping: 42, delayMs: 0 },
    cardWidth: { stiffness: 420, damping: 40, delayMs: 55 },
    cardX: { stiffness: 420, damping: 40, delayMs: 55 },
    cardY: { stiffness: 420, damping: 40, delayMs: 45 },
    pillRecoil: { stiffness: 520, damping: 45, delayMs: 85 },
    cardFlip: { stiffness: 420, damping: 40, delayMs: 0 },
    saveSlide: { stiffness: 1400, damping: 74, delayMs: 0 },
  },
});

export interface DynamicIslandTilt {
  deltaP: number;
  rotateYDeg: number;
  rotateZDeg: number;
}

export interface DynamicIslandPass1State {
  active: boolean;
  showProxyCard: boolean;
  pillOpacity: number;
  silhouetteOpacity: number;
  pillRect: RectLike;
  proxyCardRect: RectLike;
  separationPx: number;
  sminKPx: number;
  squircleRadiusPx: number;
  cardTiltZDeg: number;
}

export interface DynamicIslandPass2State {
  visible: boolean;
  opacity: number;
  glassReveal: number;
  blackVeilOpacity: number;
  flipDeg: number;
  showingBackFace: boolean;
  perspectivePx: number;
  perspectiveOriginCss: string;
  transformOriginCss: string;
  transformCss: string;
  squircleClipPathCss: string;
  squircleRadiusPx: number;
  cardRect: RectLike;
  tilt: DynamicIslandTilt;
}

export interface DynamicIslandPass3State {
  coverOpacity: number;
  headerOpacity: number;
  headerBlurPx: number;
  lowerOpacity: number;
  lowerBlurPx: number;
  lowerTranslateYPx: number;
  saveSlideProgress: number;
  saveBarOpacity: number;
  saveBarTranslateYPx: number;
}

export interface DynamicIslandState {
  mode: "open" | "close";
  handoffMode: "metaball" | "glass";
  closeStage: "none" | "retract-save" | "retract-card";
  phaseElapsedMs: number;
  cardCloseElapsedMs: number;
  glassElapsedMs: number;
  cutoffElapsedMs: number;
  pillFadeElapsedMs: number;
  pillOpacity: number;
  glassReveal: number;
  uiOpacity: number;
  pW: SpringState;
  pH: SpringState;
  pX: SpringState;
  pY: SpringState;
  pPill: SpringState;
  pFlip: SpringState;
  pSave: SpringState;
  settled: boolean;
}

export interface DynamicIslandStepResult {
  state: DynamicIslandState;
  progress: number;
  backdropOpacity: number;
  pass1: DynamicIslandPass1State;
  pass2: DynamicIslandPass2State;
  pass3: DynamicIslandPass3State;
}

/**
 * Inigo Quilez polynomial smooth-minimum for metaball SDF union.
 */
export function polynomialSmin(a: number, b: number, k: number): number {
  if (!Number.isFinite(k) || k <= 0.001) {
    return Math.min(a, b);
  }
  const h = Math.max(k - Math.abs(a - b), 0) / k;
  return Math.min(a, b) - h * h * k * 0.25;
}

/**
 * Dynamic `smin` smoothing radius `k(sep)` that tapers cleanly to `0` at `sep >= 3.5px`
 * to prevent taffy/gum-stretch artifacts on detachment, and ramps `[24, 34]px` on refusion.
 */
export function computeDynamicMetaballK(
  sepPx: number,
  mode: "open" | "close",
  kBase?: number
): number {
  if (mode === "open") {
    const base = kBase ?? DYNAMIC_ISLAND_SPEC.sminKOpenStartPx;
    if (sepPx >= DYNAMIC_ISLAND_SPEC.snapDetachGapPx) return 0;
    const taper = 1 - smoothstep(-6, DYNAMIC_ISLAND_SPEC.snapDetachGapPx, sepPx);
    return Math.max(0, base * taper);
  }
  if (sepPx >= DYNAMIC_ISLAND_SPEC.snapDetachGapPx) return 0;
  const fusionT = smoothstep(DYNAMIC_ISLAND_SPEC.snapDetachGapPx, -18, sepPx);
  return (
    DYNAMIC_ISLAND_SPEC.sminKCloseMinPx +
    (DYNAMIC_ISLAND_SPEC.sminKCloseMaxPx - DYNAMIC_ISLAND_SPEC.sminKCloseMinPx) * fusionT
  );
}

/**
 * Signed distance to a 2D superellipse squircle centered at origin (`n = 4.0`).
 */
export function sdSquircle2D(
  px: number,
  py: number,
  halfW: number,
  halfH: number,
  radius: number,
  exponentN = DYNAMIC_ISLAND_SPEC.squircleExponentN
): number {
  const r = clamp(radius, 0, Math.min(halfW, halfH));
  const qx = Math.abs(px) - (halfW - r);
  const qy = Math.abs(py) - (halfH - r);
  const mx = Math.max(qx, 0);
  const my = Math.max(qy, 0);
  const n = Math.max(2, exponentN);
  const outside = Math.pow(Math.pow(mx, n) + Math.pow(my, n), 1 / n);
  const inside = Math.min(Math.max(qx, qy), 0);
  return outside + inside - r;
}

const squircleClipCache = new Map<string, string>();

/**
 * Generates a continuous iOS superellipse (`n = 4`) CSS `clip-path: polygon(...)` string
 * in percentage coordinates for crisp GPU-accelerated squircle clipping.
 */
export function buildSquircleClipPathCss(
  width: number,
  height: number,
  radius: number,
  exponentN = DYNAMIC_ISLAND_SPEC.squircleExponentN,
  segmentsPerCorner = 10
): string {
  const w = Math.max(1, width);
  const h = Math.max(1, height);
  const r = clamp(radius, 1, Math.min(w, h) * 0.5);
  const n = Math.max(2, exponentN);
  const steps = Math.max(4, Math.round(segmentsPerCorner));
  const cacheKey = `${Math.round((w / h) * 20)}:${Math.round((r / Math.min(w, h)) * 100)}:${n}:${steps}`;
  const cached = squircleClipCache.get(cacheKey);
  if (cached) return cached;
  const pts: string[] = [];

  const pushPt = (x: number, y: number) => {
    const xp = clamp((x / w) * 100, 0, 100).toFixed(2);
    const yp = clamp((y / h) * 100, 0, 100).toFixed(2);
    pts.push(`${xp}% ${yp}%`);
  };

  // Top-right corner: angle 0 -> pi/2 from center (w - r, r)
  for (let i = 0; i <= steps; i += 1) {
    const theta = (i / steps) * (Math.PI / 2);
    const cx = Math.pow(Math.cos(theta), 2 / n);
    const cy = Math.pow(Math.sin(theta), 2 / n);
    pushPt(w - r + r * cx, r - r * cy);
  }
  // Top-left corner: angle pi/2 -> pi from center (r, r)
  for (let i = 0; i <= steps; i += 1) {
    const theta = (i / steps) * (Math.PI / 2);
    const cx = Math.pow(Math.sin(theta), 2 / n);
    const cy = Math.pow(Math.cos(theta), 2 / n);
    pushPt(r - r * cx, r - r * cy);
  }
  // Bottom-left corner: angle pi -> 3pi/2 from center (r, h - r)
  for (let i = 0; i <= steps; i += 1) {
    const theta = (i / steps) * (Math.PI / 2);
    const cx = Math.pow(Math.cos(theta), 2 / n);
    const cy = Math.pow(Math.sin(theta), 2 / n);
    pushPt(r - r * cx, h - r + r * cy);
  }
  // Bottom-right corner: angle 3pi/2 -> 2pi from center (w - r, h - r)
  for (let i = 0; i <= steps; i += 1) {
    const theta = (i / steps) * (Math.PI / 2);
    const cx = Math.pow(Math.sin(theta), 2 / n);
    const cy = Math.pow(Math.cos(theta), 2 / n);
    pushPt(w - r + r * cx, h - r + r * cy);
  }

  const result = `polygon(${pts.join(", ")})`;
  if (squircleClipCache.size >= 64) {
    const oldestKey = squircleClipCache.keys().next().value;
    if (oldestKey !== undefined) squircleClipCache.delete(oldestKey);
  }
  squircleClipCache.set(cacheKey, result);
  return result;
}

/**
 * Couples 3D `rotateY` and CCW `rotateZ` to the nonnegative width-vs-height phase lag `deltaP`.
 * Both open (width leads height) and close (height collapses ahead of width) yield `deltaP >= 0`,
 * guaranteeing identical CCW tilt direction on open and close.
 */
export function computeCoupledCardTilt(
  pW: number,
  pH: number,
  mode: "open" | "close"
): DynamicIslandTilt {
  const deltaP = clamp(pW - pH, 0, 1);
  const norm = clamp(deltaP / DYNAMIC_ISLAND_SPEC.peakDeltaP, 0, 1);
  const maxRotY =
    mode === "close"
      ? DYNAMIC_ISLAND_SPEC.maxRotateYCloseDeg
      : DYNAMIC_ISLAND_SPEC.maxRotateYOpenDeg;
  const rotateYDeg = cleanZero(maxRotY * Math.sin((Math.PI / 2) * norm));
  const rotateZDeg = cleanZero(DYNAMIC_ISLAND_SPEC.maxRotateZDeg * norm);
  return { deltaP, rotateYDeg, rotateZDeg };
}

/**
 * Balanced symmetric S-curve (`0 -> 1`) with zero velocity at both ends and
 * peak-to-average speed ratio `π / 2 ≈ 1.57x` (no exponential whiplash or tail crawl).
 */
export function easeBalanced(t: number): number {
  const c = clamp(t, 0, 1);
  return 0.5 - 0.5 * Math.cos(Math.PI * c);
}

/**
 * Exact inverse of `easeBalanced` for seamless mid-flight reversals.
 */
export function invertEaseBalanced(y: number): number {
  const c = clamp(y, 0, 1);
  return Math.acos(clamp(1 - 2 * c, -1, 1)) / Math.PI;
}

/**
 * Symmetric opacity curve keyed to 3D flip angle:
 * - Back face (`180°..90°`): `0.50`
 * - Front face (`90°..0°`): smoothly ramps `0.50 -> 1.00`
 */
export function computeFlipOpacity(flipDeg: number): number {
  if (flipDeg >= 90) return 0.5;
  return 0.5 + 0.5 * (1 - smoothstep(0, 90, flipDeg));
}

const SAVE_TUCKED_TRANSLATE_Y_PX = -18;
const PILL_FADE_MS = 120;

export function createDynamicIslandState(initialOpen = false): DynamicIslandState {
  const v = initialOpen ? 1 : 0;
  return {
    mode: initialOpen ? "open" : "close",
    handoffMode: initialOpen ? "glass" : "metaball",
    closeStage: "none",
    phaseElapsedMs: initialOpen
      ? DYNAMIC_ISLAND_SPEC.openDurationMs + 200
      : DYNAMIC_ISLAND_SPEC.closeDurationMs + 200,
    cardCloseElapsedMs: initialOpen ? 0 : DYNAMIC_ISLAND_SPEC.closeDurationMs + 200,
    glassElapsedMs: initialOpen ? DYNAMIC_ISLAND_SPEC.glassRevealDurationMs : 0,
    cutoffElapsedMs: initialOpen ? 0 : DYNAMIC_ISLAND_SPEC.closeUiCutoffMs,
    pillFadeElapsedMs: initialOpen ? PILL_FADE_MS : 0,
    pillOpacity: initialOpen ? 0 : 1,
    glassReveal: initialOpen ? 1 : 0,
    uiOpacity: initialOpen ? 1 : 0,
    pW: { value: v, velocity: 0 },
    pH: { value: v, velocity: 0 },
    pX: { value: v, velocity: 0 },
    pY: { value: v, velocity: 0 },
    pPill: { value: v, velocity: 0 },
    pFlip: { value: v, velocity: 0 },
    pSave: { value: v, velocity: 0 },
    settled: true,
  };
}

function fastCutoffEase(t: number): number {
  const c = clamp(t, 0, 1);
  return 1 - Math.pow(c, 2.6);
}

function computeRectSeparationPx(a: RectLike, b: RectLike): number {
  const gapX = Math.max(b.left - (a.left + a.width), a.left - (b.left + b.width));
  const gapY = Math.max(b.top - (a.top + a.height), a.top - (b.top + b.height));
  if (gapX > 0 || gapY > 0) {
    return Math.hypot(Math.max(gapX, 0), Math.max(gapY, 0));
  }
  return Math.max(gapX, gapY);
}

/**
 * Returns an immediately settled Dynamic Island snapshot for reduced-motion or initial mount.
 */
export function createSettledDynamicIslandFrame(
  open: boolean,
  anchorRect: RectLike | null | undefined,
  cardTargetRect: RectLike,
  viewport: { width: number; height: number }
): DynamicIslandStepResult {
  const state = createDynamicIslandState(open);
  const fallbackPill: RectLike = {
    left: 10,
    top: Math.max(16, viewport.height * 0.5 - 90),
    width: 46,
    height: 180,
  };
  const rawPill =
    anchorRect && anchorRect.width > 0 && anchorRect.height > 0 ? anchorRect : fallbackPill;
  const pillW = clamp(rawPill.width, 44, 132);
  const pillH = clamp(rawPill.height, 36, 56);
  const pillLeft = rawPill.left + (rawPill.width - pillW) * 0.5;
  const pillTop = rawPill.top + (rawPill.height - pillH) * 0.5;
  const pillCompactW = pillW * 0.72;
  const pillCompactH = pillH * 0.78;
  const pillRect: RectLike = open
    ? {
        left: pillLeft + (pillW - pillCompactW) * 0.5,
        top: pillTop + (pillH - pillCompactH) * 0.5,
        width: pillCompactW,
        height: pillCompactH,
      }
    : { left: pillLeft, top: pillTop, width: pillW, height: pillH };

  const curCardRect = open ? cardTargetRect : pillRect;
  const squircleRadiusPx =
    Math.min(curCardRect.width, curCardRect.height) * DYNAMIC_ISLAND_SPEC.squircleRadiusRatio;

  return {
    state,
    progress: open ? 1 : 0,
    backdropOpacity: open ? 1 : 0,
    pass1: {
      active: false,
      showProxyCard: false,
      pillOpacity: 0,
      silhouetteOpacity: 0,
      pillRect,
      proxyCardRect: curCardRect,
      separationPx: open ? DYNAMIC_ISLAND_SPEC.snapDetachGapPx : -10,
      sminKPx: 0,
      squircleRadiusPx,
      cardTiltZDeg: 0,
    },
    pass2: {
      visible: open,
      opacity: open ? 1 : 0,
      glassReveal: open ? 1 : 0,
      blackVeilOpacity: open ? 0 : 1,
      flipDeg: open ? 0 : 180,
      showingBackFace: !open,
      perspectivePx: DYNAMIC_ISLAND_SPEC.perspectivePx,
      perspectiveOriginCss: `${DYNAMIC_ISLAND_SPEC.perspectiveOriginXPct}% ${DYNAMIC_ISLAND_SPEC.perspectiveOriginYPct}%`,
      transformOriginCss: "50% 50%",
      transformCss: "",
      squircleClipPathCss: buildSquircleClipPathCss(
        curCardRect.width,
        curCardRect.height,
        squircleRadiusPx
      ),
      squircleRadiusPx,
      cardRect: curCardRect,
      tilt: { deltaP: 0, rotateYDeg: 0, rotateZDeg: 0 },
    },
    pass3: {
      coverOpacity: open ? 1 : 0,
      headerOpacity: open ? 1 : 0,
      headerBlurPx: 0,
      lowerOpacity: open ? 1 : 0,
      lowerBlurPx: 0,
      lowerTranslateYPx: 0,
      saveSlideProgress: open ? 1 : 0,
      saveBarOpacity: open ? 1 : 0,
      saveBarTranslateYPx: open ? 0 : SAVE_TUCKED_TRANSLATE_Y_PX,
    },
  };
}

/**
 * Advances the 3-pass Dynamic Island dual-track animation pipeline by `dtSec`.
 */
export function stepDynamicIsland(
  prev: Readonly<DynamicIslandState>,
  targetOpen: boolean,
  dtSec: number,
  anchorRect: RectLike | null | undefined,
  cardTargetRect: RectLike,
  viewport: { width: number; height: number }
): DynamicIslandStepResult {
  const nextMode: "open" | "close" = targetOpen ? "open" : "close";
  const modeChanged = prev.mode !== nextMode;
  const safeDt = clamp(Number.isFinite(dtSec) ? dtSec : 1 / 60, 0, MAX_INTEGRATION_DT_SEC);
  const dtMs = safeDt * 1000;

  let phaseElapsedMs = modeChanged ? dtMs : prev.phaseElapsedMs + dtMs;
  let cardCloseElapsedMs = modeChanged ? 0 : prev.cardCloseElapsedMs;
  let glassElapsedMs = modeChanged ? 0 : prev.glassElapsedMs;
  let cutoffElapsedMs = modeChanged ? 0 : prev.cutoffElapsedMs;
  let pillFadeElapsedMs = modeChanged ? 0 : prev.pillFadeElapsedMs;
  let handoffMode = prev.handoffMode;
  let closeStage: "none" | "retract-save" | "retract-card" =
    nextMode === "open" ? "none" : modeChanged ? "retract-save" : prev.closeStage;

  if (prev.settled && !modeChanged) {
    return createSettledDynamicIslandFrame(targetOpen, anchorRect, cardTargetRect, viewport);
  }

  if (modeChanged && nextMode === "open") {
    if (prev.handoffMode === "glass") {
      glassElapsedMs = Math.max(
        prev.glassReveal * DYNAMIC_ISLAND_SPEC.glassRevealDurationMs,
        invertEaseBalanced(prev.pFlip.value) * 340
      );
      const resumedP = Math.max(prev.pX.value, prev.pW.value, prev.pH.value);
      phaseElapsedMs = Math.max(150, invertEaseBalanced(resumedP) * 540);
      pillFadeElapsedMs = PILL_FADE_MS;
    } else {
      const resumedP = Math.max(prev.pX.value, prev.pW.value, prev.pH.value);
      phaseElapsedMs = invertEaseBalanced(resumedP) * 500 + dtMs;
    }
  } else if (modeChanged && nextMode === "close") {
    if (prev.handoffMode === "metaball") {
      closeStage = "retract-card";
      cutoffElapsedMs = DYNAMIC_ISLAND_SPEC.closeUiCutoffMs;
      const resumedP = Math.max(prev.pX.value, prev.pW.value, prev.pH.value);
      cardCloseElapsedMs = invertEaseBalanced(1 - resumedP) * 420 + dtMs;
    } else if (prev.pSave.value <= 0.08) {
      closeStage = "retract-card";
      const resumedP = Math.max(prev.pX.value, prev.pW.value, prev.pH.value);
      cardCloseElapsedMs = invertEaseBalanced(1 - resumedP) * 420 + dtMs;
    } else {
      closeStage = "retract-save";
      phaseElapsedMs = invertEaseBalanced(1 - prev.pSave.value) * 160 + dtMs;
    }
  } else if (nextMode === "close" && closeStage === "none") {
    closeStage = prev.pSave.value > 0.08 ? "retract-save" : "retract-card";
  }

  let pW = 0;
  let pH = 0;
  let pX = 0;
  let pY = 0;
  let pPill = 0;
  let pFlip = 0;
  let pSave = 0;

  if (nextMode === "open") {
    const tCard = phaseElapsedMs;
    pX = easeBalanced(clamp(tCard / 500, 0, 1));
    pY = easeBalanced(clamp((tCard - 20) / 500, 0, 1));
    pW = easeBalanced(clamp(tCard / 480, 0, 1));
    pH = easeBalanced(clamp((tCard - 70) / 470, 0, 1));
    pPill = easeBalanced(clamp(tCard / 300, 0, 1));
    pSave = easeBalanced(clamp((tCard - 520) / 230, 0, 1));
  } else if (closeStage === "retract-save") {
    pW = prev.pW.value;
    pH = prev.pH.value;
    pX = prev.pX.value;
    pY = prev.pY.value;
    pPill = prev.pPill.value;
    pFlip = prev.pFlip.value;
    pSave = 1 - easeBalanced(clamp(phaseElapsedMs / 160, 0, 1));
    if (pSave <= 0.005 || phaseElapsedMs >= 160) {
      pSave = 0;
      closeStage = "retract-card";
      cardCloseElapsedMs = 0;
    }
  } else {
    cardCloseElapsedMs += dtMs;
    const tc = cardCloseElapsedMs;
    pH = 1 - easeBalanced(clamp(tc / 380, 0, 1));
    pW = 1 - easeBalanced(clamp((tc - 55) / 385, 0, 1));
    pX = 1 - easeBalanced(clamp((tc - 30) / 410, 0, 1));
    pY = 1 - easeBalanced(clamp((tc - 20) / 420, 0, 1));
    pPill = 1 - easeBalanced(clamp((tc - 60) / 380, 0, 1));
    pFlip = 1 - easeBalanced(clamp(tc / 320, 0, 1));
    pSave = 0;
  }

  const freezeCardClose = nextMode === "close" && closeStage === "retract-save";

  const makeChannel = (val: number, settled: boolean): SpringStepResult => ({
    value: val,
    velocity: 0,
    settled,
  });
  const pWRes = makeChannel(pW, nextMode === "open" ? phaseElapsedMs >= 480 : closeStage === "retract-card" && cardCloseElapsedMs >= 440);
  const pHRes = makeChannel(pH, nextMode === "open" ? phaseElapsedMs >= 540 : closeStage === "retract-card" && cardCloseElapsedMs >= 380);
  const pXRes = makeChannel(pX, nextMode === "open" ? phaseElapsedMs >= 500 : closeStage === "retract-card" && cardCloseElapsedMs >= 440);
  const pYRes = makeChannel(pY, nextMode === "open" ? phaseElapsedMs >= 520 : closeStage === "retract-card" && cardCloseElapsedMs >= 440);
  const pPillRes = makeChannel(pPill, nextMode === "open" ? phaseElapsedMs >= 300 : closeStage === "retract-card" && cardCloseElapsedMs >= 440);
  const pSaveRes = makeChannel(pSave, nextMode === "open" ? phaseElapsedMs >= 750 : pSave <= 0);

  const fallbackPill: RectLike = {
    left: 146,
    top: Math.max(16, viewport.height - 190),
    width: 118,
    height: 44,
  };
  const rawPill =
    anchorRect && anchorRect.width > 0 && anchorRect.height > 0 ? anchorRect : fallbackPill;
  const pillW = clamp(rawPill.width, 44, 132);
  const pillH = clamp(rawPill.height, 36, 56);
  const pillLeft = rawPill.left + (rawPill.width - pillW) * 0.5;
  const pillTop = rawPill.top + (rawPill.height - pillH) * 0.5;
  const pillCompactW = pillW * 0.72;
  const pillCompactH = pillH * 0.78;
  const curPillW = pillW + (pillCompactW - pillW) * pPill;
  const curPillH = pillH + (pillCompactH - pillH) * pPill;
  const pillRect: RectLike = {
    left: pillLeft + (pillW - curPillW) * 0.5,
    top: pillTop + (pillH - curPillH) * 0.5,
    width: curPillW,
    height: curPillH,
  };
  const pillCompactRect: RectLike = {
    left: pillLeft + (pillW - pillCompactW) * 0.5,
    top: pillTop + (pillH - pillCompactH) * 0.5,
    width: pillCompactW,
    height: pillCompactH,
  };

  const preWidth = pillW;
  const preHeight = Math.max(pillH, Math.min(cardTargetRect.height, pillH * 1.35));
  const curW = Math.max(12, preWidth + (cardTargetRect.width - preWidth) * pW);
  const curH = Math.max(12, preHeight + (cardTargetRect.height - preHeight) * pH);
  const curLeft = pillLeft + (cardTargetRect.left - pillLeft) * pX;
  const curTop = pillTop + (cardTargetRect.top - pillTop) * pY;
  const curCardRect: RectLike = { left: curLeft, top: curTop, width: curW, height: curH };

  const boxSep = computeRectSeparationPx(pillRect, curCardRect);
  const targetBoxSep = computeRectSeparationPx(pillCompactRect, cardTargetRect);
  const separationPx =
    targetBoxSep >= DYNAMIC_ISLAND_SPEC.snapDetachGapPx
      ? boxSep
      : Math.max(boxSep, -6 + clamp(Math.max(pW, pX, pY) / 0.52, 0, 1) * 10.5);
  const squircleRadiusPx = Math.min(curW, curH) * DYNAMIC_ISLAND_SPEC.squircleRadiusRatio;

  let glassReveal = handoffMode === "glass" ? prev.glassReveal : 0;
  let uiCutoffFactor = handoffMode === "glass" ? prev.uiOpacity : 0;
  let pillOpacity = prev.pillOpacity;

  if (nextMode === "open") {
    if (handoffMode === "metaball" && (separationPx >= DYNAMIC_ISLAND_SPEC.snapDetachGapPx || phaseElapsedMs >= 240)) {
      handoffMode = "glass";
      glassElapsedMs = 0;
      pillFadeElapsedMs = 0;
      glassReveal = 0;
      pillOpacity = 1;
      pFlip = 0;
    } else if (handoffMode === "glass") {
      glassElapsedMs += dtMs;
      pillFadeElapsedMs += dtMs;
      glassReveal = clamp(glassElapsedMs / DYNAMIC_ISLAND_SPEC.glassRevealDurationMs, 0, 1);
      pillOpacity = clamp(1 - pillFadeElapsedMs / PILL_FADE_MS, 0, 1);
      pFlip = easeBalanced(clamp(glassElapsedMs / 340, 0, 1));
    } else {
      glassReveal = 0;
      pillOpacity = 1;
      pFlip = 0;
    }
  } else {
    if (handoffMode === "metaball") {
      uiCutoffFactor = 0;
      glassReveal = 0;
      pillOpacity = 1;
    } else if (freezeCardClose) {
      uiCutoffFactor = prev.uiOpacity;
      glassReveal = prev.glassReveal;
      pillOpacity = 0;
    } else {
      if (cardCloseElapsedMs >= 270) {
        cutoffElapsedMs += dtMs;
        const cutT = clamp(cutoffElapsedMs / DYNAMIC_ISLAND_SPEC.closeUiCutoffMs, 0, 1);
        const eased = fastCutoffEase(cutT);
        uiCutoffFactor = Math.min(prev.uiOpacity, eased);
        glassReveal = Math.min(prev.glassReveal, eased);
        if (cutT >= 1 || cardCloseElapsedMs >= 303) {
          handoffMode = "metaball";
          uiCutoffFactor = 0;
          glassReveal = 0;
          pillOpacity = 1;
        }
      } else {
        uiCutoffFactor = prev.uiOpacity;
        glassReveal = prev.glassReveal;
        pillOpacity = 0;
      }
    }
  }

  const pFlipRes = makeChannel(pFlip, nextMode === "open" ? pFlip >= 1 : pFlip <= 0);

  const allSettled =
    pWRes.settled &&
    pHRes.settled &&
    pXRes.settled &&
    pYRes.settled &&
    pPillRes.settled &&
    pSaveRes.settled &&
    (nextMode === "open"
      ? pFlipRes.settled && glassReveal >= 1 && pillOpacity <= 0.005
      : handoffMode === "metaball" && closeStage === "retract-card");

  const tilt = allSettled ? { deltaP: 0, rotateYDeg: 0, rotateZDeg: 0 } : computeCoupledCardTilt(pW, pH, nextMode);
  const flipDeg = allSettled ? (targetOpen ? 0 : 180) : cleanZero(180 * (1 - pFlip));
  const showingBackFace = flipDeg > 90;
  const sminKPx = computeDynamicMetaballK(separationPx, nextMode);

  let silhouetteOpacity = 0;
  if (handoffMode === "metaball") {
    silhouetteOpacity =
      nextMode === "open"
        ? 0.5 * easeBalanced(clamp(phaseElapsedMs / 120, 0, 1))
        : 0.5 * (1 - easeBalanced(clamp((cardCloseElapsedMs - 303) / 137, 0, 1)));
  } else if (nextMode === "open") {
    silhouetteOpacity = 0.5 * pillOpacity;
  }

  const pass1Active =
    nextMode === "open"
      ? !allSettled && (handoffMode === "metaball" || pillOpacity > 0.005)
      : !allSettled && handoffMode === "metaball";
  const showProxyCard = handoffMode === "metaball" && !allSettled;

  const pass2Visible = handoffMode === "glass" && (targetOpen || !allSettled);
  const pass2Opacity = pass2Visible ? (allSettled && targetOpen ? 1 : computeFlipOpacity(flipDeg)) : 0;
  const blackVeilOpacity = pass2Visible ? clamp(1 - glassReveal, 0, 1) : 1;
  const backdropOpacity = allSettled
    ? targetOpen
      ? 1
      : 0
    : nextMode === "open"
      ? easeBalanced(clamp(phaseElapsedMs / 360, 0, 1))
      : closeStage === "retract-save"
        ? 1
        : 1 - easeBalanced(clamp(cardCloseElapsedMs / 440, 0, 1));

  const sx = curCardRect.width / Math.max(1, cardTargetRect.width);
  const sy = curCardRect.height / Math.max(1, cardTargetRect.height);
  const dx =
    curCardRect.left + curCardRect.width * 0.5 - (cardTargetRect.left + cardTargetRect.width * 0.5);
  const dy =
    curCardRect.top + curCardRect.height * 0.5 - (cardTargetRect.top + cardTargetRect.height * 0.5);
  const isIdentity = allSettled && targetOpen;

  const transformCss = isIdentity
    ? ""
    : `translate3d(${dx.toFixed(2)}px, ${dy.toFixed(2)}px, 0) scale(${sx.toFixed(4)}, ${sy.toFixed(4)}) rotateY(${flipDeg.toFixed(2)}deg) rotateZ(${tilt.rotateZDeg.toFixed(2)}deg)`;

  const squircleClipPathCss = buildSquircleClipPathCss(curW, curH, squircleRadiusPx);

  let pass3: DynamicIslandPass3State;
  if (nextMode === "open") {
    const coverT = smoothstep(140, 320, phaseElapsedMs);
    const headerT = smoothstep(240, 420, phaseElapsedMs);
    const lowerT = smoothstep(300, 480, phaseElapsedMs);
    pass3 = {
      coverOpacity: allSettled ? 1 : coverT,
      headerOpacity: allSettled ? 1 : headerT,
      headerBlurPx: 0,
      lowerOpacity: allSettled ? 1 : lowerT,
      lowerBlurPx: 0,
      lowerTranslateYPx: allSettled ? 0 : cleanZero((1 - lowerT) * 6),
      saveSlideProgress: allSettled ? 1 : pSave,
      saveBarOpacity: allSettled ? 1 : smoothstep(0.15, 0.95, pSave),
      saveBarTranslateYPx: allSettled ? 0 : cleanZero((1 - pSave) * SAVE_TUCKED_TRANSLATE_Y_PX),
    };
  } else {
    pass3 = {
      coverOpacity: uiCutoffFactor,
      headerOpacity: uiCutoffFactor,
      headerBlurPx: 0,
      lowerOpacity: uiCutoffFactor,
      lowerBlurPx: 0,
      lowerTranslateYPx: 0,
      saveSlideProgress: pSave,
      saveBarOpacity: smoothstep(0.15, 1, pSave) * uiCutoffFactor,
      saveBarTranslateYPx: cleanZero((1 - pSave) * SAVE_TUCKED_TRANSLATE_Y_PX),
    };
  }

  return {
    state: {
      mode: nextMode,
      handoffMode,
      closeStage,
      phaseElapsedMs,
      cardCloseElapsedMs,
      glassElapsedMs,
      cutoffElapsedMs,
      pillFadeElapsedMs,
      pillOpacity,
      glassReveal,
      uiOpacity: nextMode === "open" ? pass3.headerOpacity : uiCutoffFactor,
      pW: { value: pWRes.value, velocity: pWRes.velocity },
      pH: { value: pHRes.value, velocity: pHRes.velocity },
      pX: { value: pXRes.value, velocity: pXRes.velocity },
      pY: { value: pYRes.value, velocity: pYRes.velocity },
      pPill: { value: pPillRes.value, velocity: pPillRes.velocity },
      pFlip: { value: pFlipRes.value, velocity: pFlipRes.velocity },
      pSave: { value: pSaveRes.value, velocity: pSaveRes.velocity },
      settled: allSettled,
    },
    progress: clamp((pW + pH) * 0.5, 0, 1),
    backdropOpacity,
    pass1: {
      active: pass1Active,
      showProxyCard,
      pillOpacity,
      silhouetteOpacity,
      pillRect,
      proxyCardRect: curCardRect,
      separationPx,
      sminKPx,
      squircleRadiusPx,
      cardTiltZDeg: tilt.rotateZDeg,
    },
    pass2: {
      visible: pass2Visible,
      opacity: pass2Opacity,
      glassReveal,
      blackVeilOpacity,
      flipDeg,
      showingBackFace,
      perspectivePx: DYNAMIC_ISLAND_SPEC.perspectivePx,
      perspectiveOriginCss: `${DYNAMIC_ISLAND_SPEC.perspectiveOriginXPct}% ${DYNAMIC_ISLAND_SPEC.perspectiveOriginYPct}%`,
      transformOriginCss: "50% 50%",
      transformCss,
      squircleClipPathCss,
      squircleRadiusPx,
      cardRect: curCardRect,
      tilt,
    },
    pass3,
  };
}

export const FLEX_COVER_DRAG_THRESHOLD_PX = 8;

export interface CoverDragGestureParams {
  startX: number;
  startY: number;
  currentX: number;
  currentY: number;
  cardRect: RectLike;
  direction: "row" | "column";
  currentPlacement: "start" | "end";
  initialPanX: number;
  initialPanY: number;
}

export interface CoverDragGestureResult {
  exceededThreshold: boolean;
  panX: number;
  panY: number;
  dragOffsetX: number;
  dragOffsetY: number;
  swapTargetPlacement: "start" | "end" | null;
}

/**
 * Pure tap-vs-drag disambiguator and cover-swap evaluator for direct cover manipulation.
 */
export function evaluateCoverDragGesture(
  params: CoverDragGestureParams
): CoverDragGestureResult {
  const dx = params.currentX - params.startX;
  const dy = params.currentY - params.startY;
  const dist = Math.hypot(dx, dy);
  const exceededThreshold = dist > FLEX_COVER_DRAG_THRESHOLD_PX;

  const w = Math.max(1, params.cardRect.width);
  const h = Math.max(1, params.cardRect.height);
  const panX = clamp(params.initialPanX + (dx / (w * 0.45)), -1, 1);
  const panY = clamp(params.initialPanY + (dy / (h * 0.45)), -1, 1);

  let swapTargetPlacement: "start" | "end" | null = null;
  if (exceededThreshold) {
    if (params.direction === "row") {
      const midX = params.cardRect.left + w * 0.5;
      if (params.currentPlacement === "start" && params.currentX > midX && dx > w * 0.24) {
        swapTargetPlacement = "end";
      } else if (params.currentPlacement === "end" && params.currentX < midX && dx < -w * 0.24) {
        swapTargetPlacement = "start";
      }
    } else {
      const midY = params.cardRect.top + h * 0.5;
      if (params.currentPlacement === "start" && params.currentY > midY && dy > h * 0.24) {
        swapTargetPlacement = "end";
      } else if (params.currentPlacement === "end" && params.currentY < midY && dy < -h * 0.24) {
        swapTargetPlacement = "start";
      }
    }
  }

  return {
    exceededThreshold,
    panX,
    panY,
    dragOffsetX: exceededThreshold ? dx : 0,
    dragOffsetY: exceededThreshold ? dy : 0,
    swapTargetPlacement,
  };
}
