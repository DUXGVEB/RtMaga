/**
 * Pure, frame-rate-independent motion physics & optical-effect math for the Flex Share Card:
 * - Real damped harmonic spring integrator with C1-continuous mid-flight interruption
 * - Shared-element FLIP morph transform + scale-compensated border-radius interpolation
 * - Synchronized underlying details view scale (`1.0 -> 0.95`) & scrim dim (`0 -> 0.48`)
 * - Interactive 3D tilt (mobile gyroscope with dynamic neutral calibration + PC pointer parallax)
 * - GPU-composited specular glare sweep & angle-reactive RGB chromatic aberration
 * - Live continuous Radiant gradient orb motion gating & periodic transforms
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

export interface RadiantMotionGateInput {
  bgMode: "solid" | "radiant";
  isOpen: boolean;
  isExporting: boolean;
  reducedMotion: boolean;
  pageVisible?: boolean;
}

export interface RadiantOrbMotionFrame {
  orbAXPct: number;
  orbAYPct: number;
  orbBXPct: number;
  orbBYPct: number;
  sheenDeg: number;
  orbATransform: string;
  orbBTransform: string;
  sheenTransform: string;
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

/**
 * Determines whether live continuous Radiant background orb motion should run.
 * Automatically pauses in Solid mode, during close, during export, when hidden, or under reduced motion.
 */
export function shouldAnimateRadiantPreview(input: Readonly<RadiantMotionGateInput>): boolean {
  if (input.reducedMotion) return false;
  if (input.bgMode !== "radiant") return false;
  if (!input.isOpen) return false;
  if (input.isExporting) return false;
  if (input.pageVisible === false) return false;
  return true;
}

/**
 * Computes seamless `2π`-periodic GPU transforms (`translate3d`, `rotate`, `scale`)
 * for the live Radiant preview gradient orb layers.
 */
export function computeRadiantOrbTransforms(phaseRadians: number): RadiantOrbMotionFrame {
  const theta = Number.isFinite(phaseRadians) ? phaseRadians : 0;
  const orbAXPct = Math.cos(theta) * 14;
  const orbAYPct = Math.sin(theta) * 11;
  const orbAScale = 1 + 0.08 * Math.sin(theta);

  const orbBXPct = -Math.cos(theta + Math.PI * 0.35) * 16;
  const orbBYPct = -Math.sin(theta + Math.PI * 0.35) * 13;
  const orbBScale = 1 + 0.09 * Math.cos(theta + Math.PI * 0.35);

  const sheenDeg = ((theta * 180) / Math.PI) % 360;

  return {
    orbAXPct,
    orbAYPct,
    orbBXPct,
    orbBYPct,
    sheenDeg,
    orbATransform: `translate3d(${orbAXPct.toFixed(2)}%, ${orbAYPct.toFixed(2)}%, 0) scale(${orbAScale.toFixed(4)})`,
    orbBTransform: `translate3d(${orbBXPct.toFixed(2)}%, ${orbBYPct.toFixed(2)}%, 0) scale(${orbBScale.toFixed(4)})`,
    sheenTransform: `translate3d(0, 0, 0) rotate(${sheenDeg.toFixed(2)}deg) scale(1.18)`,
  };
}
