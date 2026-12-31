import type { ActionReturn } from "svelte/action";
import type { TransitionConfig } from "svelte/transition";
import {
  buildSpringCssLinear,
  buildSpringKeyframes,
  clamp,
  easeSpringClose,
  easeSpringOpen,
  easeSpringOpenH,
  easeSpringOpenW,
  getMorphSpringParams,
  lerp,
  mapRange,
  registerSpringDriver,
  Spring,
  SPRING_CLOSE_DURATION_MS,
  SPRING_OPEN_DURATION_MS,
  SPRING_PHYSICS,
  SPRING_PRESETS,
} from "./springEngine.ts";
import {
  exceedsTouchSlop,
  PRESS_CONFIRM_DELAY_MS,
  TOUCH_SLOP_PX,
} from "./touchGuard.ts";

export {
  buildSpringCssLinear,
  buildSpringKeyframes,
  clamp,
  easeSpringClose,
  easeSpringOpen,
  easeSpringOpenH,
  easeSpringOpenW,
  getMorphSpringParams,
  lerp,
  mapRange,
  registerSpringDriver,
  Spring,
  SPRING_CLOSE_DURATION_MS,
  SPRING_OPEN_DURATION_MS,
  SPRING_PHYSICS,
  SPRING_PRESETS,
};

export const MOTION_EASING = {
  snappyCss: buildSpringCssLinear(
    SPRING_PRESETS.close.stiffness,
    SPRING_PRESETS.close.dampingRatio,
    SPRING_CLOSE_DURATION_MS,
    28
  ),
  springCss: buildSpringCssLinear(
    SPRING_PHYSICS.stiffness,
    SPRING_PHYSICS.bounce,
    SPRING_OPEN_DURATION_MS,
    36
  ),
  sheetCss: buildSpringCssLinear(
    SPRING_PHYSICS.stiffness,
    SPRING_PHYSICS.bounce,
    SPRING_OPEN_DURATION_MS,
    36
  ),
  tactileCss: buildSpringCssLinear(
    SPRING_PHYSICS.stiffness,
    SPRING_PHYSICS.bounce,
    SPRING_OPEN_DURATION_MS,
    36
  ),
  dismissCss: buildSpringCssLinear(
    SPRING_PRESETS.close.stiffness,
    SPRING_PRESETS.close.dampingRatio,
    SPRING_CLOSE_DURATION_MS,
    24
  ),
  heroCss: buildSpringCssLinear(
    SPRING_PHYSICS.stiffness,
    SPRING_PHYSICS.bounce,
    SPRING_OPEN_DURATION_MS,
    36
  ),
} as const;

export const MOTION_DURATION = {
  press: 100,
  rebound: 380,
  fast: 240,
  base: 380,
  overlay: 400,
  sheet: SPRING_OPEN_DURATION_MS,
  fab: SPRING_OPEN_DURATION_MS,
  dismiss: SPRING_CLOSE_DURATION_MS,
  slow: 420,
  heroFlight: SPRING_OPEN_DURATION_MS,
  flipMax: 320,
  staggerStep: 24,
  staggerMaxTotal: 160,
  staggerMaxItems: 12,
  longListSkipThreshold: 36,
  flipSkipThreshold: 48,
} as const;

let reducedMotionPref = false;

export function setReducedMotion(value: boolean): void {
  reducedMotionPref = Boolean(value);
  if (typeof document !== "undefined") {
    document.documentElement.dataset.reduceMotion = reducedMotionPref ? "true" : "false";
  }
}

export function prefersReducedMotion(): boolean {
  if (reducedMotionPref) return true;
  if (typeof document !== "undefined" && document.documentElement.dataset.reduceMotion === "true") {
    return true;
  }
  return false;
}

export function easeSnappy(x: number): number {
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  let t = x;
  for (let i = 0; i < 5; i += 1) {
    const inv = 1 - t;
    const bx = 0.6 * t * inv * inv + t * t * t - x;
    const dbx = 0.6 * (inv * inv - 2 * t * inv) + 3 * t * t;
    if (Math.abs(dbx) < 1e-6) break;
    t = Math.max(0, Math.min(1, t - bx / dbx));
  }
  return 3 * t * t - 2 * t * t * t;
}

export function easeSpringSoft(t: number): number {
  return easeSpringOpen(t);
}

export function easeOutQuart(t: number): number {
  const clamped = Math.max(0, Math.min(1, t));
  return 1 - Math.pow(1 - clamped, 4);
}

export function easeOutQuint(t: number): number {
  const clamped = Math.max(0, Math.min(1, t));
  return 1 - Math.pow(1 - clamped, 5);
}

export function flipDuration(ms = 240, totalCount?: number): number {
  if (prefersReducedMotion()) return 0;
  if (totalCount !== undefined && totalCount > MOTION_DURATION.flipSkipThreshold) {
    return 0;
  }
  return Math.max(0, Math.min(ms, MOTION_DURATION.flipMax));
}

export function shouldStaggerItem(index: number, totalCount: number): boolean {
  if (prefersReducedMotion()) return false;
  if (totalCount > MOTION_DURATION.longListSkipThreshold) return false;
  return index >= 0 && index < MOTION_DURATION.staggerMaxItems;
}

export function staggerDelay(
  index: number,
  stepMs: number = MOTION_DURATION.staggerStep,
  maxTotalMs: number = MOTION_DURATION.staggerMaxTotal,
  totalCount?: number
): number {
  if (prefersReducedMotion()) return 0;
  if (index <= 0) return 0;
  if (totalCount !== undefined && !shouldStaggerItem(index, totalCount)) return 0;
  if (index >= MOTION_DURATION.staggerMaxItems) return 0;
  return Math.min(index * stepMs, Math.min(maxTotalMs, MOTION_DURATION.staggerMaxTotal));
}

const ZERO_TRANSITION: TransitionConfig = { duration: 0 };

export function backdropFade(
  _node: Element,
  params: { duration?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(480, Math.max(110, params.duration ?? 220));
  return {
    duration,
    easing: easeSnappy,
    css: (t) => `opacity: ${clamp(t, 0, 1).toFixed(3)};`,
  };
}

export function modalScale(
  _node: Element,
  params: { duration?: number; y?: number; start?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(480, Math.max(380, params.duration ?? SPRING_OPEN_DURATION_MS));
  const y = params.y ?? 12;
  const start = params.start ?? 0.91;
  return {
    duration,
    easing: easeSpringOpen,
    css: (t, u) => {
      const scale = start + (1 - start) * t;
      const ty = u * y;
      const opacity = clamp(t * 1.6, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale3d(${scale.toFixed(4)}, ${scale.toFixed(4)}, 1);`;
    },
  };
}

export function modalDismiss(
  _node: Element,
  params: { duration?: number; y?: number; start?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(300, Math.max(200, params.duration ?? 240));
  const y = params.y ?? 8;
  const start = params.start ?? 0.94;
  return {
    duration,
    easing: easeSpringClose,
    css: (t, u) => {
      const scale = start + (1 - start) * t;
      const ty = u * y;
      const opacity = clamp(t * 1.25, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale3d(${scale.toFixed(4)}, ${scale.toFixed(4)}, 1);`;
    },
  };
}

export function glassMenu(
  _node: Element,
  params: { duration?: number; origin?: string; start?: number; y?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(480, Math.max(140, params.duration ?? SPRING_OPEN_DURATION_MS));
  const origin = params.origin ?? "top right";
  const start = params.start ?? 0.86;
  const y = params.y ?? -6;
  return {
    duration,
    easing: (rawT) => rawT,
    css: (rawT) => {
      const pW = easeSpringOpenW(rawT);
      const pH = easeSpringOpenH(rawT);
      const pAvg = (pW + pH) * 0.5;
      const sx = start + (1 - start) * pW;
      const sy = start + (1 - start) * pH;
      const ty = (1 - pH) * y;
      const opacity = clamp(pAvg * 1.75, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform-origin: ${origin}; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1);`;
    },
  };
}

export function glassSheet(
  _node: Element,
  params: { duration?: number; distance?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(640, Math.max(400, params.duration ?? SPRING_OPEN_DURATION_MS));
  const distance = params.distance ?? 56;
  return {
    duration,
    easing: (rawT) => rawT,
    css: (rawT) => {
      const pH = easeSpringOpenH(rawT);
      const pW = easeSpringOpenW(rawT);
      const sx = 0.97 + 0.03 * pW;
      const sy = 0.96 + 0.04 * pH;
      const ty = (1 - pH) * distance;
      const opacity = clamp(pH * 1.75, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform-origin: center bottom; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1);`;
    },
  };
}

export function glassSheetOut(
  _node: Element,
  params: { duration?: number; distance?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(480, Math.max(200, params.duration ?? SPRING_CLOSE_DURATION_MS));
  const distance = params.distance ?? 64;
  return {
    duration,
    easing: easeSpringClose,
    css: (t, u) => {
      const scale = 0.97 + 0.03 * t;
      const ty = u * distance;
      const opacity = clamp(t * 1.35, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform-origin: center bottom; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale3d(${scale.toFixed(4)}, ${scale.toFixed(4)}, 1);`;
    },
  };
}

export function fabPillMorph(
  _node: Element,
  params: { duration?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(480, Math.max(380, params.duration ?? SPRING_OPEN_DURATION_MS));
  return {
    duration,
    easing: (rawT) => rawT,
    css: (rawT) => {
      const pW = easeSpringOpenW(rawT);
      const pH = easeSpringOpenH(rawT);
      const sx = 0.84 + 0.16 * pW;
      const sy = 0.3 + 0.7 * pH;
      const ty = (1 - pH) * 10;
      const opacity = clamp(((pW + pH) * 0.5) * 1.85, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform-origin: center bottom; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1);`;
    },
  };
}

export function adaptiveOverlay(
  _node: Element,
  params: { isMobile?: boolean; duration?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  if (params.isMobile) {
    return glassSheet(_node, { duration: params.duration ?? SPRING_OPEN_DURATION_MS, distance: 48 });
  }
  return modalScale(_node, { duration: params.duration ?? SPRING_OPEN_DURATION_MS, y: 12, start: 0.92 });
}

export function drawerSlide(
  _node: Element,
  params: { side?: "right" | "left" | "bottom" | "top"; duration?: number; distance?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const side = params.side ?? "bottom";
  const duration = Math.min(480, Math.max(380, params.duration ?? SPRING_OPEN_DURATION_MS));
  const distance = params.distance ?? 44;
  return {
    duration,
    easing: easeSpringOpen,
    css: (t, u) => {
      const offset = u * distance;
      let tx = 0;
      let ty = 0;
      if (side === "right") tx = offset;
      else if (side === "left") tx = -offset;
      else if (side === "bottom") ty = offset;
      else ty = -offset;
      const opacity = clamp(t * 1.6, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform: translate3d(${tx.toFixed(2)}px, ${ty.toFixed(2)}px, 0);`;
    },
  };
}

export function popoverPop(
  _node: Element,
  params: { duration?: number; y?: number; start?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(460, Math.max(340, params.duration ?? 380));
  const y = params.y ?? 8;
  const start = params.start ?? 0.92;
  return {
    duration,
    easing: easeSpringOpen,
    css: (t, u) => {
      const scale = start + (1 - start) * t;
      const ty = u * y;
      const opacity = clamp(t * 1.6, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function viewReveal(
  _node: Element,
  params: { duration?: number; y?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(440, Math.max(340, params.duration ?? 380));
  const y = params.y ?? 12;
  return {
    duration,
    easing: easeSpringOpen,
    css: (t, u) => {
      const opacity = clamp(t * 1.5, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform: translate3d(0, ${(u * y).toFixed(2)}px, 0);`;
    },
  };
}

export function adaptiveReaderPanel(
  _node: Element,
  params: { isMobile?: boolean; duration?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  if (params.isMobile) {
    return drawerSlide(_node, {
      side: "bottom",
      distance: 48,
      duration: params.duration ?? SPRING_OPEN_DURATION_MS,
    });
  }
  return popoverPop(_node, {
    duration: params.duration ?? 380,
    y: -8,
    start: 0.93,
  });
}

export function tabSlide(
  _node: Element,
  params: { dir?: -1 | 0 | 1; axis?: "x" | "y"; duration?: number; distance?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const dir = params.dir ?? 0;
  if (dir === 0) {
    return viewReveal(_node, { duration: params.duration ?? 380, y: 10 });
  }
  const axis = params.axis ?? "x";
  const duration = Math.min(440, Math.max(340, params.duration ?? 380));
  const distance = params.distance ?? (axis === "y" ? 28 : 40);
  return {
    duration,
    easing: easeSpringOpen,
    css: (t, u) => {
      const opacity = clamp(0.35 + t * 0.75, 0, 1);
      const offset = (u * dir * distance).toFixed(2);
      const transform =
        axis === "y"
          ? `translate3d(0, ${offset}px, 0)`
          : `translate3d(${offset}px, 0, 0)`;
      return `opacity: ${opacity.toFixed(3)}; transform: ${transform};`;
    },
  };
}

export function toastSlide(
  _node: Element,
  params: { duration?: number; from?: "top" | "bottom" } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(460, Math.max(380, params.duration ?? 400));
  const dir = params.from === "top" ? -1 : 1;
  return {
    duration,
    easing: easeSpringOpen,
    css: (t, u) => {
      const scale = 0.93 + 0.07 * t;
      const opacity = clamp(t * 1.65, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform: translate3d(0, ${(u * dir * 16).toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function badgePop(
  _node: Element,
  params: { duration?: number; start?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(440, Math.max(320, params.duration ?? 360));
  const start = Math.min(0.98, Math.max(0.5, params.start ?? 0.78));
  return {
    duration,
    easing: easeSpringOpen,
    css: (t) => {
      const scale = start + (1 - start) * t;
      const opacity = clamp(t, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform: scale(${scale.toFixed(4)});`;
    },
  };
}

export function collapseReveal(
  _node: Element,
  params: { duration?: number; y?: number; startScale?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(440, Math.max(320, params.duration ?? 360));
  const y = params.y ?? 8;
  const startScale = Math.min(1, Math.max(0.9, params.startScale ?? 0.965));
  return {
    duration,
    easing: easeOutQuart,
    css: (t, u) => {
      const scale = startScale + (1 - startScale) * t;
      const ty = -u * y;
      const opacity = clamp(t * 1.5, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform-origin: top center; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function quickCollapseReveal(
  _node: Element,
  params: { duration?: number; y?: number; startScale?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(260, Math.max(100, params.duration ?? 140));
  const y = params.y ?? 6;
  const startScale = Math.min(1, Math.max(0.92, params.startScale ?? 0.975));
  return {
    duration,
    easing: easeOutQuart,
    css: (t, u) => {
      const scale = startScale + (1 - startScale) * t;
      const ty = -u * y;
      const opacity = clamp(t * 1.65, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform-origin: top center; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function itemExit(
  _node: Element,
  params: { duration?: number; scale?: number; y?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) return ZERO_TRANSITION;
  const duration = Math.min(300, Math.max(200, params.duration ?? 240));
  const scaleStart = Math.min(1, Math.max(0.88, params.scale ?? 0.94));
  const y = params.y ?? 6;
  return {
    duration,
    easing: easeSpringClose,
    css: (t, u) => {
      const scale = scaleStart + (1 - scaleStart) * t;
      const opacity = clamp(t, 0, 1);
      return `opacity: ${opacity.toFixed(3)}; transform: translate3d(0, ${(u * y).toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function pressable(
  node: HTMLElement,
  enabled = true
): ActionReturn<boolean | undefined> {
  let active = enabled;
  let confirmTimer: number | null = null;
  let tapFlashTimer: number | null = null;
  let pressed = false;
  let trackingPointerId: number | null = null;
  let startX = 0;
  let startY = 0;

  const isCard = node.classList.contains("card-press");
  const pressScale = isCard ? 0.955 : 0.91;
  const spScale = new Spring(1);

  node.dataset.springPress = "true";

  const driver = registerSpringDriver({
    step(fixedDt) {
      const stiffness = pressed ? SPRING_PRESETS.press.stiffness : SPRING_PHYSICS.stiffness;
      const damping = pressed ? 0.68 : SPRING_PHYSICS.bounce;
      spScale.step(fixedDt, stiffness, damping);
    },
    render() {
      const s = clamp(spScale.x, 0.84, 1.08);
      node.style.transform = `scale3d(${s.toFixed(4)}, ${s.toFixed(4)}, 1)`;
    },
    isSettled() {
      return !pressed && spScale.isSettled(0.0005, 0.002);
    },
    onSettle() {
      spScale.snap(1);
      node.style.transform = "";
      node.style.willChange = "";
    },
  });

  const clearConfirm = () => {
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
    delete node.dataset.pressPending;
  };

  const clearTapFlash = () => {
    if (tapFlashTimer !== null) {
      window.clearTimeout(tapFlashTimer);
      tapFlashTimer = null;
    }
  };

  const release = () => {
    trackingPointerId = null;
    clearConfirm();
    clearTapFlash();
    delete node.dataset.pressed;
    if (!pressed) {
      if (spScale.target !== 1 || !spScale.isSettled(0.0005, 0.002)) {
        spScale.target = 1;
        driver.wake();
      }
      return;
    }
    pressed = false;
    spScale.target = 1;
    driver.wake();
  };

  const onPointerLeave = (e: PointerEvent) => {
    if (e.pointerType !== "mouse" && trackingPointerId === null && tapFlashTimer !== null) {
      return;
    }
    if (trackingPointerId !== null && trackingPointerId !== e.pointerId) {
      return;
    }
    release();
  };

  const onVisibilityChange = () => {
    if (document.visibilityState === "hidden") {
      release();
    }
  };

  const engagePress = () => {
    clearTapFlash();
    pressed = true;
    delete node.dataset.pressPending;
    node.style.willChange = "transform";
    node.dataset.pressed = "true";
    spScale.target = pressScale;
    driver.wake();
  };

  const onPointerDown = (e: PointerEvent) => {
    if (!active || prefersReducedMotion()) return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    if (node instanceof HTMLButtonElement && node.disabled) return;
    clearConfirm();
    clearTapFlash();
    trackingPointerId = e.pointerId;
    startX = e.clientX;
    startY = e.clientY;
    if (e.pointerType === "mouse") {
      engagePress();
      return;
    }
    node.dataset.pressPending = "true";
    confirmTimer = window.setTimeout(() => {
      confirmTimer = null;
      if (trackingPointerId === e.pointerId) {
        engagePress();
      }
    }, 32);
  };

  const onPointerMove = (e: PointerEvent) => {
    if (trackingPointerId !== e.pointerId) return;
    if (exceedsTouchSlop(startX, startY, e.clientX, e.clientY, TOUCH_SLOP_PX)) {
      release();
    }
  };

  const onPointerUp = (e: PointerEvent) => {
    if (trackingPointerId !== e.pointerId) {
      release();
      return;
    }
    const moved = exceedsTouchSlop(startX, startY, e.clientX, e.clientY, TOUCH_SLOP_PX);
    trackingPointerId = null;
    clearConfirm();
    if (moved) {
      release();
      return;
    }
    if (!pressed) {
      spScale.x = Math.min(spScale.x, pressScale + 0.02);
      spScale.v = -1.8;
      spScale.target = 1;
      node.style.willChange = "transform";
      node.dataset.pressed = "true";
      driver.wake();
      clearTapFlash();
      tapFlashTimer = window.setTimeout(() => {
        tapFlashTimer = null;
        delete node.dataset.pressed;
      }, 110);
      return;
    }
    pressed = false;
    spScale.target = 1;
    driver.wake();
    clearTapFlash();
    tapFlashTimer = window.setTimeout(() => {
      tapFlashTimer = null;
      delete node.dataset.pressed;
    }, 70);
  };

  node.addEventListener("pointerdown", onPointerDown, { passive: true });
  node.addEventListener("pointermove", onPointerMove, { passive: true });
  node.addEventListener("pointerup", onPointerUp, { passive: true });
  node.addEventListener("pointercancel", release, { passive: true });
  node.addEventListener("pointerleave", onPointerLeave, { passive: true });
  node.addEventListener("blur", release, { passive: true });
  window.addEventListener("blur", release, { passive: true });
  document.addEventListener("visibilitychange", onVisibilityChange, { passive: true });

  return {
    update(nextEnabled?: boolean) {
      active = nextEnabled ?? true;
      if (!active) {
        release();
      }
    },
    destroy() {
      clearConfirm();
      clearTapFlash();
      driver.destroy();
      delete node.dataset.pressed;
      delete node.dataset.springPress;
      node.style.transform = "";
      node.style.willChange = "";
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("pointermove", onPointerMove);
      node.removeEventListener("pointerup", onPointerUp);
      node.removeEventListener("pointercancel", release);
      node.removeEventListener("pointerleave", onPointerLeave);
      node.removeEventListener("blur", release);
      window.removeEventListener("blur", release);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    },
  };
}

export function springSegmentedPill(
  container: HTMLElement,
  activeKey: string | number | boolean
): ActionReturn<string | number | boolean> {
  const pill = document.createElement("div");
  pill.className = "seg-spring-pill";
  pill.setAttribute("aria-hidden", "true");
  container.classList.add("seg-spring-host");
  container.prepend(pill);

  const spX = new Spring(0);
  const spY = new Spring(0);
  const spW = new Spring(0);
  const spH = new Spring(0);
  let initialized = false;
  let lastKey = activeKey;

  const phaseRatio = SPRING_PHYSICS.elasticity / 100;
  const kX = SPRING_PHYSICS.stiffness;
  const kW = SPRING_PHYSICS.stiffness * (1 - phaseRatio * 0.35);
  const z = SPRING_PHYSICS.bounce;

  const renderPill = () => {
    const w = Math.max(0, spW.x);
    const h = Math.max(0, spH.x);
    if (w < 1 || h < 1) {
      pill.style.opacity = "0";
      return;
    }
    const speedX = Math.abs(spX.v);
    const stretch = clamp((speedX / 900) * phaseRatio, 0, phaseRatio * 0.65);
    const sx = 1 + stretch * 0.45;
    const sy = 1 - stretch * 0.3;
    const hostW = container.clientWidth;
    const padX = Math.max(2, (w * (sx - 1)) * 0.5 + 2);
    const maxX = hostW > w ? Math.max(padX, hostW - w - padX) : spX.x;
    const clampedX = hostW > w ? clamp(spX.x, padX, maxX) : spX.x;

    pill.style.opacity = "1";
    pill.style.width = `${w.toFixed(2)}px`;
    pill.style.height = `${h.toFixed(2)}px`;
    pill.style.transform = `translate3d(${clampedX.toFixed(2)}px, ${spY.x.toFixed(2)}px, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1)`;
  };

  const driver = registerSpringDriver({
    step(fixedDt) {
      spX.step(fixedDt, kX, z);
      spY.step(fixedDt, kX, z);
      spW.step(fixedDt, kW, z);
      spH.step(fixedDt, kX, z);
    },
    render: renderPill,
    isSettled() {
      return (
        spX.isSettled(0.08, 0.4) &&
        spY.isSettled(0.08, 0.4) &&
        spW.isSettled(0.08, 0.4) &&
        spH.isSettled(0.08, 0.4)
      );
    },
    onSettle() {
      spX.snap();
      spY.snap();
      spW.snap();
      spH.snap();
      renderPill();
      pill.style.willChange = "";
    },
  });

  const measureActive = (animate: boolean) => {
    const activeEl = container.querySelector<HTMLElement>(
      '[aria-checked="true"], [data-seg-active="true"]'
    );
    if (!activeEl) {
      pill.style.opacity = "0";
      return;
    }
    const x = activeEl.offsetLeft;
    const y = activeEl.offsetTop;
    const w = activeEl.offsetWidth;
    const h = activeEl.offsetHeight;
    if (w <= 0 || h <= 0) return;

    if (!initialized || !animate) {
      initialized = true;
      spX.snap(x);
      spY.snap(y);
      spW.snap(w);
      spH.snap(h);
      renderPill();
      return;
    }

    spX.target = x;
    spY.target = y;
    spW.target = w;
    spH.target = h;
    pill.style.willChange = "transform";
    driver.wake();
  };

  let initRaf: number | null =
    typeof requestAnimationFrame === "function"
      ? requestAnimationFrame(() => {
          initRaf = null;
          measureActive(false);
        })
      : null;

  let resizeObserver: ResizeObserver | null = null;
  if (typeof ResizeObserver === "function") {
    resizeObserver = new ResizeObserver(() => {
      measureActive(false);
    });
    resizeObserver.observe(container);
  }

  return {
    update(nextKey: string | number | boolean) {
      if (nextKey === lastKey) return;
      lastKey = nextKey;
      const shouldAnimate = !prefersReducedMotion();
      if (typeof requestAnimationFrame === "function") {
        requestAnimationFrame(() => measureActive(shouldAnimate));
      } else {
        measureActive(shouldAnimate);
      }
    },
    destroy() {
      if (initRaf !== null && typeof cancelAnimationFrame === "function") {
        cancelAnimationFrame(initRaf);
        initRaf = null;
      }
      resizeObserver?.disconnect();
      driver.destroy();
      pill.remove();
      container.classList.remove("seg-spring-host");
    },
  };
}

export function pulseHighlight(node: HTMLElement | null): () => void {
  if (!node || prefersReducedMotion() || typeof node.animate !== "function") {
    return () => {};
  }
  const frames = buildSpringKeyframes(
    24,
    (p, rawT) => {
      const bell = Math.sin(rawT * Math.PI);
      const scale = 1 + 0.032 * bell * Math.min(1.15, Math.max(0, p));
      return {
        transform: `scale3d(${scale.toFixed(4)}, ${scale.toFixed(4)}, 1)`,
        opacity: 1,
      };
    },
    easeSpringOpen
  );
  const anim = node.animate(frames, {
    duration: SPRING_OPEN_DURATION_MS,
    easing: "linear",
    fill: "none",
  });
  return () => {
    try {
      anim.cancel();
    } catch {
    }
  };
}

export const PAGE_FLIP_DURATION_MS = 320;
export const PAGE_FLIP_EASING = "cubic-bezier(0.22, 1, 0.36, 1)";

export function readElementTranslateX(el: HTMLElement | null): number {
  if (!el || typeof window === "undefined") return 0;
  const tf = window.getComputedStyle(el).transform;
  if (!tf || tf === "none") return 0;
  try {
    const m = new DOMMatrixReadOnly(tf);
    return Number.isFinite(m.m41) ? m.m41 : 0;
  } catch {
    return 0;
  }
}

export function animatePageSlide(
  el: HTMLElement,
  fromTransform: string,
  toTransform: string,
  durationMs: number = PAGE_FLIP_DURATION_MS
): Animation | null {
  if (prefersReducedMotion() || typeof el.animate !== "function" || durationMs <= 0) {
    return null;
  }
  return el.animate(
    [{ transform: fromTransform }, { transform: toTransform }],
    {
      duration: durationMs,
      easing: PAGE_FLIP_EASING,
      fill: "forwards",
    }
  );
}

export function createOverlayGuard(cooldownMs = 170) {
  let lockedUntil = 0;
  return {
    canAct(): boolean {
      return performance.now() >= lockedUntil;
    },
    lock(ms = cooldownMs): void {
      lockedUntil = performance.now() + ms;
    },
    reset(): void {
      lockedUntil = 0;
    },
  };
}
