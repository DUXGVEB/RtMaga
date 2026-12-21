export const SPRING_PHYSICS = Object.freeze({
  bounce: 0.62,
  stiffness: 340,
  elasticity: 14,
  speed: 1,
  fixedDt: 1 / 240,
  maxRawDt: 0.05,
});

export interface SpringSpec {
  readonly stiffness: number;
  readonly dampingRatio: number;
}

export const SPRING_PRESETS = Object.freeze({
  primary: Object.freeze<SpringSpec>({
    stiffness: SPRING_PHYSICS.stiffness,
    dampingRatio: SPRING_PHYSICS.bounce,
  }),
  close: Object.freeze<SpringSpec>({
    stiffness: SPRING_PHYSICS.stiffness * 1.15,
    dampingRatio: Math.min(0.82, SPRING_PHYSICS.bounce + 0.16),
  }),
  press: Object.freeze<SpringSpec>({
    stiffness: 520,
    dampingRatio: SPRING_PHYSICS.bounce,
  }),
  closeBounce: Object.freeze<SpringSpec>({
    stiffness: 420,
    dampingRatio: 0.46,
  }),
  pill: Object.freeze<SpringSpec>({
    stiffness: 380,
    dampingRatio: 0.68,
  }),
  sliderDrag: Object.freeze<SpringSpec>({
    stiffness: 540,
    dampingRatio: 0.7,
  }),
});

export interface MorphSpringParams {
  kH: number;
  kW: number;
  kY: number;
  zMain: number;
  kR: number;
  zR: number;
}

export function getMorphSpringParams(isOpen: boolean): MorphSpringParams {
  const baseK = SPRING_PHYSICS.stiffness;
  const baseZ = SPRING_PHYSICS.bounce;
  const phaseRatio = SPRING_PHYSICS.elasticity / 100;

  const kH = isOpen ? baseK * (1 + phaseRatio * 0.55) : baseK * 1.18;
  const kW = isOpen ? baseK * (1 - phaseRatio * 0.45) : baseK * 1.12;
  const kY = isOpen ? baseK * (1 + phaseRatio * 0.35) : baseK * 1.15;
  const zMain = isOpen ? baseZ : Math.min(0.82, baseZ + 0.16);
  const kR = baseK * 1.05;
  const zR = Math.min(0.85, zMain + 0.1);

  return { kH, kW, kY, zMain, kR, zR };
}

export function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

export function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

export function mapRange(
  v: number,
  inMin: number,
  inMax: number,
  outMin: number,
  outMax: number
): number {
  if (inMax === inMin) return outMax;
  const t = clamp((v - inMin) / (inMax - inMin), 0, 1);
  return lerp(outMin, outMax, t);
}

export class Spring {
  x: number;
  v: number;
  target: number;

  constructor(value = 0) {
    this.x = value;
    this.v = 0;
    this.target = value;
  }

  step(dt: number, stiffness: number, dampingRatio: number): void {
    const c = 2 * dampingRatio * Math.sqrt(stiffness);
    const a = -stiffness * (this.x - this.target) - c * this.v;
    this.v += a * dt;
    this.x += this.v * dt;
  }

  isSettled(posEps = 0.0006, velEps = 0.0025): boolean {
    return Math.abs(this.x - this.target) <= posEps && Math.abs(this.v) <= velEps;
  }

  snap(value = this.target): void {
    this.x = value;
    this.v = 0;
    this.target = value;
  }
}

export interface MorphSpringSet {
  readonly spW: Spring;
  readonly spH: Spring;
  readonly spR: Spring;
  readonly spY: Spring;
  setTarget: (target: number) => void;
  step: (fixedDt: number, isOpen: boolean) => void;
  isSettled: (posEps?: number, velEps?: number) => boolean;
  snap: (value: number) => void;
  progress: () => { pW: number; pH: number; pR: number; pY: number; pAvg: number };
}

export function createMorphSpringSet(initial = 0): MorphSpringSet {
  const spW = new Spring(initial);
  const spH = new Spring(initial);
  const spR = new Spring(initial);
  const spY = new Spring(initial);

  return {
    spW,
    spH,
    spR,
    spY,
    setTarget(target: number) {
      spW.target = target;
      spH.target = target;
      spR.target = target;
      spY.target = target;
    },
    step(fixedDt: number, isOpen: boolean) {
      const { kH, kW, kY, zMain, kR, zR } = getMorphSpringParams(isOpen);
      spH.step(fixedDt, kH, zMain);
      spW.step(fixedDt, kW, zMain);
      spY.step(fixedDt, kY, zMain);
      spR.step(fixedDt, kR, zR);
    },
    isSettled(posEps = 0.0005, velEps = 0.002) {
      return (
        spH.isSettled(posEps, velEps) &&
        spW.isSettled(posEps, velEps) &&
        spY.isSettled(posEps, velEps) &&
        spR.isSettled(posEps, velEps)
      );
    },
    snap(value: number) {
      spH.snap(value);
      spW.snap(value);
      spY.snap(value);
      spR.snap(value);
    },
    progress() {
      const pW = spW.x;
      const pH = spH.x;
      return { pW, pH, pR: spR.x, pY: spY.x, pAvg: (pW + pH) * 0.5 };
    },
  };
}

export function computeMorphClipInset(
  stageW: number,
  stageH: number,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): string {
  const insetTop = Math.max(0, y);
  const insetRight = Math.max(0, stageW - (x + w));
  const insetBottom = Math.max(0, stageH - (y + h));
  const insetLeft = Math.max(0, x);
  return `inset(${insetTop.toFixed(2)}px ${insetRight.toFixed(2)}px ${insetBottom.toFixed(2)}px ${insetLeft.toFixed(2)}px round ${r.toFixed(2)}px)`;
}

export function computeMorphContentMetrics(
  pAvg: number,
  isOpen: boolean
): { scale: number; opacity: number } {
  return {
    scale: 0.72 + 0.28 * pAvg,
    opacity: isOpen ? mapRange(pAvg, 0.22, 0.68, 0, 1) : mapRange(pAvg, 0.35, 0.78, 0, 1),
  };
}

export interface SpringDriver {
  step: (fixedDt: number) => void;
  render: () => void;
  isSettled: () => boolean;
  onSettle?: () => void;
}

export interface SpringDriverHandle {
  wake: () => void;
  sleep: () => void;
  destroy: () => void;
}

interface InternalDriverEntry {
  driver: SpringDriver;
  accumulator: number;
  active: boolean;
  destroyed: boolean;
}

const activeEntries = new Set<InternalDriverEntry>();
let rafId: number | null = null;
let lastFrameTime = 0;
let visibilityBound = false;

function bindVisibilityReset(): void {
  if (visibilityBound || typeof document === "undefined") return;
  visibilityBound = true;
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && rafId !== null) {
      lastFrameTime = performance.now();
    }
  });
}

function tickScheduler(now: number): void {
  rafId = null;
  if (activeEntries.size === 0) return;

  const rawDt = clamp((now - lastFrameTime) / 1000, 0, SPRING_PHYSICS.maxRawDt);
  lastFrameTime = now;
  const scaledDt = rawDt * SPRING_PHYSICS.speed;
  const fixedDt = SPRING_PHYSICS.fixedDt;

  const entries = Array.from(activeEntries);
  for (let i = 0; i < entries.length; i += 1) {
    const entry = entries[i];
    if (entry.destroyed || !entry.active) {
      activeEntries.delete(entry);
      continue;
    }

    entry.accumulator += scaledDt;
    let steps = 0;
    while (entry.accumulator >= fixedDt && steps < 24) {
      entry.driver.step(fixedDt);
      entry.accumulator -= fixedDt;
      steps += 1;
    }
    if (steps >= 24) {
      entry.accumulator = 0;
    }

    entry.driver.render();

    if (entry.driver.isSettled()) {
      entry.active = false;
      entry.accumulator = 0;
      activeEntries.delete(entry);
      entry.driver.onSettle?.();
    }
  }

  if (activeEntries.size > 0 && typeof requestAnimationFrame === "function") {
    rafId = requestAnimationFrame(tickScheduler);
  }
}

function isReducedMotionActive(): boolean {
  return (
    typeof document !== "undefined" &&
    document.documentElement?.dataset?.reduceMotion === "true"
  );
}

export function registerSpringDriver(driver: SpringDriver): SpringDriverHandle {
  const entry: InternalDriverEntry = {
    driver,
    accumulator: 0,
    active: false,
    destroyed: false,
  };

  bindVisibilityReset();

  const wake = () => {
    if (entry.destroyed) return;
    if (isReducedMotionActive() || typeof requestAnimationFrame !== "function") {
      entry.active = false;
      entry.accumulator = 0;
      activeEntries.delete(entry);
      for (let i = 0; i < 360 && !driver.isSettled(); i += 1) {
        driver.step(SPRING_PHYSICS.fixedDt);
      }
      driver.render();
      if (driver.isSettled()) {
        driver.onSettle?.();
      }
      return;
    }
    if (!entry.active) {
      entry.active = true;
      entry.accumulator = 0;
      activeEntries.add(entry);
    }
    if (rafId === null) {
      lastFrameTime = performance.now();
      rafId = requestAnimationFrame(tickScheduler);
    }
  };

  const sleep = () => {
    entry.active = false;
    entry.accumulator = 0;
    activeEntries.delete(entry);
  };

  const destroy = () => {
    entry.destroyed = true;
    sleep();
  };

  return { wake, sleep, destroy };
}

const curveCache = new Map<string, Float32Array>();

export function buildSpringCurveTable(
  stiffness: number,
  dampingRatio: number,
  durationMs: number
): Float32Array {
  const key = `${stiffness.toFixed(2)}|${dampingRatio.toFixed(3)}|${Math.round(durationMs)}`;
  const cached = curveCache.get(key);
  if (cached) return cached;

  const totalSteps = Math.max(16, Math.round((durationMs / 1000) / SPRING_PHYSICS.fixedDt));
  const table = new Float32Array(totalSteps + 1);
  const sp = new Spring(0);
  sp.target = 1;

  table[0] = 0;
  for (let i = 1; i <= totalSteps; i += 1) {
    sp.step(SPRING_PHYSICS.fixedDt, stiffness, dampingRatio);
    table[i] = sp.x;
  }

  const endVal = table[totalSteps];
  const residual = 1 - endVal;
  const tailStart = Math.floor(totalSteps * 0.88);
  const tailSpan = Math.max(1, totalSteps - tailStart);
  for (let i = tailStart; i <= totalSteps; i += 1) {
    const blend = (i - tailStart) / tailSpan;
    const smooth = blend * blend * (3 - 2 * blend);
    table[i] += residual * smooth;
  }
  table[totalSteps] = 1;

  curveCache.set(key, table);
  return table;
}

export function evaluateSpringCurve(table: Float32Array, t: number): number {
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  const maxIdx = table.length - 1;
  const f = t * maxIdx;
  const lo = Math.floor(f);
  const hi = Math.min(maxIdx, lo + 1);
  const frac = f - lo;
  return table[lo] + (table[hi] - table[lo]) * frac;
}

export function createSpringEasing(
  stiffness: number = SPRING_PHYSICS.stiffness,
  dampingRatio: number = SPRING_PHYSICS.bounce,
  durationMs = 420
): (t: number) => number {
  const table = buildSpringCurveTable(stiffness, dampingRatio, durationMs);
  return (t: number) => evaluateSpringCurve(table, t);
}

const openParams = getMorphSpringParams(true);
const closeParams = getMorphSpringParams(false);

export const SPRING_OPEN_DURATION_MS = 420;
export const SPRING_CLOSE_DURATION_MS = 280;

export const easeSpringOpen = createSpringEasing(
  SPRING_PHYSICS.stiffness,
  SPRING_PHYSICS.bounce,
  SPRING_OPEN_DURATION_MS
);

export const easeSpringOpenH = createSpringEasing(
  openParams.kH,
  openParams.zMain,
  SPRING_OPEN_DURATION_MS
);

export const easeSpringOpenW = createSpringEasing(
  openParams.kW,
  openParams.zMain,
  SPRING_OPEN_DURATION_MS
);

export const easeSpringClose = createSpringEasing(
  closeParams.kY,
  closeParams.zMain,
  SPRING_CLOSE_DURATION_MS
);

export function buildSpringKeyframes(
  steps: number,
  buildFrame: (p: number, rawT: number) => Keyframe,
  easing: (t: number) => number = easeSpringOpen
): Keyframe[] {
  const safeSteps = Math.max(8, Math.round(steps));
  const frames: Keyframe[] = [];
  for (let i = 0; i <= safeSteps; i += 1) {
    const rawT = i / safeSteps;
    const p = easing(rawT);
    const frame = buildFrame(p, rawT);
    frame.offset = rawT;
    frames.push(frame);
  }
  return frames;
}

export function buildSpringCssLinear(
  stiffness: number = SPRING_PHYSICS.stiffness,
  dampingRatio: number = SPRING_PHYSICS.bounce,
  durationMs = SPRING_OPEN_DURATION_MS,
  samples = 36
): string {
  const table = buildSpringCurveTable(stiffness, dampingRatio, durationMs);
  const parts: string[] = [];
  for (let i = 0; i <= samples; i += 1) {
    const t = i / samples;
    const val = evaluateSpringCurve(table, t);
    parts.push(i === 0 ? "0" : i === samples ? "1" : val.toFixed(4));
  }
  return `linear(${parts.join(", ")})`;
}
