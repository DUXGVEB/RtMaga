export const TILT_POWER = 2.35;
export const TILT_MAX_DEG = 30;
export const TILT_SOFTNESS = 48;
export const TILT_HOLD_MS = 110;

export interface TiltSpringState {
  isPressing: boolean;
  targetNx: number;
  targetNy: number;
  targetRotX: number;
  targetRotY: number;
  currentRotX: number;
  currentRotY: number;
  velRotX: number;
  velRotY: number;
  currentScale: number;
  targetScale: number;
  velScale: number;
  currentZ: number;
  targetZ: number;
  velZ: number;
  targetPctX: number;
  targetPctY: number;
  currentPctX: number;
  currentPctY: number;
  targetGlow: number;
  currentGlow: number;
}

export interface TiltCssProps {
  transform: string;
  boxShadow: string;
  borderOpacity: string;
  borderBackground: string;
  glareOpacity: string;
  glareBackground: string;
  glareTransform: string;
}

function clamp(val: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, val));
}

export function createTiltSpringState(): TiltSpringState {
  return {
    isPressing: false,
    targetNx: 0,
    targetNy: 0,
    targetRotX: 0,
    targetRotY: 0,
    currentRotX: 0,
    currentRotY: 0,
    velRotX: 0,
    velRotY: 0,
    currentScale: 1,
    targetScale: 1,
    velScale: 0,
    currentZ: 0,
    targetZ: 0,
    velZ: 0,
    targetPctX: 50,
    targetPctY: 50,
    currentPctX: 50,
    currentPctY: 50,
    targetGlow: 0,
    currentGlow: 0,
  };
}

export function evalTiltCurve(t: number, power = TILT_POWER): number {
  return Math.pow(clamp(t, 0, 1), power);
}

export function applyTiltPointer(
  state: TiltSpringState,
  relX: number,
  relY: number,
  width: number,
  height: number,
  maxTilt = TILT_MAX_DEG,
  power = TILT_POWER
): void {
  if (width <= 0 || height <= 0) return;
  const nx = clamp((relX - width / 2) / (width / 2), -1, 1);
  const ny = clamp((relY - height / 2) / (height / 2), -1, 1);
  state.targetNx = nx;
  state.targetNy = ny;
  const magX = evalTiltCurve(Math.abs(nx), power);
  const magY = evalTiltCurve(Math.abs(ny), power);
  state.targetRotY = Math.sign(nx) * magX * maxTilt || 0;
  state.targetRotX = -Math.sign(ny) * magY * maxTilt || 0;
  state.targetPctX = ((nx + 1) / 2) * 100;
  state.targetPctY = ((ny + 1) / 2) * 100;
  const edgeProximity = Math.max(Math.abs(nx), Math.abs(ny));
  state.targetGlow = 0.18 + 0.82 * evalTiltCurve(edgeProximity, power);
}

export function setTiltPressing(
  state: TiltSpringState,
  pressing: boolean,
  softness = TILT_SOFTNESS
): void {
  state.isPressing = pressing;
  if (pressing) {
    const softNorm = (clamp(softness, 20, 100) - 20) / 80;
    state.targetScale = 0.972 - softNorm * 0.012;
    state.targetZ = -(10 + softNorm * 8);
    return;
  }
  state.targetNx = 0;
  state.targetNy = 0;
  state.targetRotX = 0;
  state.targetRotY = 0;
  state.targetScale = 1;
  state.targetZ = 0;
  state.targetGlow = 0;
}

export function stepTiltSpring(state: TiltSpringState, softness = TILT_SOFTNESS): boolean {
  const softNorm = (clamp(softness, 20, 100) - 20) / 80;
  const rotStiffness = state.isPressing ? 0.16 - softNorm * 0.085 : 0.11 - softNorm * 0.055;
  const rotDamping = state.isPressing ? 0.72 + softNorm * 0.1 : 0.78 + softNorm * 0.09;
  const pressStiffness = 0.14 - softNorm * 0.07;
  const pressDamping = 0.74 + softNorm * 0.1;

  state.velRotX = (state.velRotX + (state.targetRotX - state.currentRotX) * rotStiffness) * rotDamping;
  state.velRotY = (state.velRotY + (state.targetRotY - state.currentRotY) * rotStiffness) * rotDamping;
  state.currentRotX += state.velRotX;
  state.currentRotY += state.velRotY;

  state.velScale = (state.velScale + (state.targetScale - state.currentScale) * pressStiffness) * pressDamping;
  state.currentScale += state.velScale;

  state.velZ = (state.velZ + (state.targetZ - state.currentZ) * pressStiffness) * pressDamping;
  state.currentZ += state.velZ;

  const lightLerp = 0.16 - softNorm * 0.06;
  state.currentPctX += (state.targetPctX - state.currentPctX) * lightLerp;
  state.currentPctY += (state.targetPctY - state.currentPctY) * lightLerp;
  state.currentGlow += (state.targetGlow - state.currentGlow) * (state.isPressing ? 0.14 : 0.09);

  if (state.isPressing) return true;

  const settled =
    Math.abs(state.currentRotX) < 0.01 &&
    Math.abs(state.currentRotY) < 0.01 &&
    Math.abs(state.velRotX) < 0.01 &&
    Math.abs(state.velRotY) < 0.01 &&
    Math.abs(state.currentScale - 1) < 0.0005 &&
    Math.abs(state.velScale) < 0.0005 &&
    Math.abs(state.currentZ) < 0.02 &&
    Math.abs(state.velZ) < 0.02 &&
    state.currentGlow < 0.004;

  if (settled) {
    state.currentRotX = 0;
    state.currentRotY = 0;
    state.velRotX = 0;
    state.velRotY = 0;
    state.currentScale = 1;
    state.velScale = 0;
    state.currentZ = 0;
    state.velZ = 0;
    state.currentGlow = 0;
    return false;
  }
  return true;
}

export function getTiltCss(state: TiltSpringState): TiltCssProps {
  const pressRatio = clamp(-state.currentZ / 18, 0, 1);
  const shadowX = (-state.currentRotY * 1.15).toFixed(1);
  const shadowY = (state.currentRotX * 1.15 + 22 - pressRatio * 10).toFixed(1);
  const shadowBlur = (46 - pressRatio * 18).toFixed(1);
  const shadowAlpha = (0.62 - pressRatio * 0.12).toFixed(2);
  const pctX = state.currentPctX.toFixed(1);
  const pctY = state.currentPctY.toFixed(1);
  const glareDx = ((state.currentPctX - 50) * 0.5).toFixed(2);
  const glareDy = ((state.currentPctY - 50) * 0.5).toFixed(2);

  return {
    transform: `translateZ(${state.currentZ.toFixed(2)}px) rotateX(${state.currentRotX.toFixed(2)}deg) rotateY(${state.currentRotY.toFixed(2)}deg) scale(${state.currentScale.toFixed(4)})`,
    boxShadow: `${shadowX}px ${shadowY}px ${shadowBlur}px rgba(0, 0, 0, ${shadowAlpha}), 0 0 0 1px rgba(255, 255, 255, 0.07)`,
    borderOpacity: state.currentGlow.toFixed(3),
    borderBackground: `radial-gradient(210px circle at ${pctX}% ${pctY}%, rgba(255, 255, 255, 0.96) 0%, rgba(255, 255, 255, 0.55) 28%, rgba(255, 255, 255, 0.14) 52%, transparent 72%)`,
    glareOpacity: "0",
    glareBackground: `radial-gradient(260px circle at ${pctX}% ${pctY}%, rgba(255, 255, 255, 0.14) 0%, rgba(255, 255, 255, 0.04) 36%, transparent 70%)`,
    glareTransform: `translate3d(${glareDx}%, ${glareDy}%, 0)`,
  };
}
