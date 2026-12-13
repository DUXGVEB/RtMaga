import type { ActionReturn } from "svelte/action";
import type { TransitionConfig } from "svelte/transition";
import {
  exceedsTouchSlop,
  PRESS_CONFIRM_DELAY_MS,
  TOUCH_SLOP_PX,
} from "./touchGuard.ts";

export const MOTION_EASING = {
  snappyCss: "cubic-bezier(0.2, 0, 0, 1)",
  springCss: "cubic-bezier(0.22, 1.16, 0.36, 1)",
  sheetCss: "cubic-bezier(0.22, 1.08, 0.36, 1)",
  tactileCss: "cubic-bezier(0.22, 1.24, 0.36, 1)",
  dismissCss: "cubic-bezier(0.32, 0, 0.67, 0)",
  heroCss: "cubic-bezier(0.22, 1, 0.36, 1)",
} as const;

export const MOTION_DURATION = {
  press: 110,
  rebound: 180,
  fast: 150,
  base: 220,
  overlay: 230,
  sheet: 290,
  fab: 280,
  dismiss: 165,
  slow: 240,
  heroFlight: 260,
  flipMax: 200,
  staggerStep: 26,
  staggerMaxTotal: 180,
  staggerMaxItems: 12,
  longListSkipThreshold: 36,
  flipSkipThreshold: 48,
} as const;

let reduceMotion = false;

function osPrefersReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function setReducedMotion(value: boolean): void {
  reduceMotion = value;
  if (typeof document !== "undefined") {
    document.documentElement.dataset.reduceMotion = value ? "true" : "false";
  }
}

export function prefersReducedMotion(): boolean {
  return reduceMotion || osPrefersReducedMotion();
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
  const x = Math.max(0, Math.min(1, t));
  if (x === 0 || x === 1) return x;
  const decay = Math.exp(-6.2 * x);
  return 1 - decay * (Math.cos(4.6 * x) + 0.52 * Math.sin(4.6 * x));
}

export function easeOutQuart(t: number): number {
  const clamped = Math.max(0, Math.min(1, t));
  return 1 - Math.pow(1 - clamped, 4);
}

export function easeOutQuint(t: number): number {
  const clamped = Math.max(0, Math.min(1, t));
  return 1 - Math.pow(1 - clamped, 5);
}

export function flipDuration(ms = 180, totalCount?: number): number {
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
  if (prefersReducedMotion() || index <= 0) return 0;
  if (totalCount !== undefined && !shouldStaggerItem(index, totalCount)) return 0;
  if (index >= MOTION_DURATION.staggerMaxItems) return 0;
  return Math.min(index * stepMs, Math.min(maxTotalMs, MOTION_DURATION.staggerMaxTotal));
}

export function backdropFade(
  _node: Element,
  params: { duration?: number } = {}
): TransitionConfig {
  const duration = prefersReducedMotion() ? 0 : (params.duration ?? 180);
  return {
    duration,
    easing: easeSnappy,
    css: (t) => `opacity: ${t};`,
  };
}

export function modalScale(
  _node: Element,
  params: { duration?: number; y?: number; start?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(240, Math.max(120, params.duration ?? 210));
  const y = params.y ?? 8;
  const start = params.start ?? 0.955;
  return {
    duration,
    easing: easeSpringSoft,
    css: (t, u) => {
      const scale = start + (1 - start) * t;
      const ty = u * y;
      return `opacity: ${Math.min(1, t * 1.4).toFixed(3)}; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function glassMenu(
  _node: Element,
  params: { duration?: number; origin?: string; start?: number; y?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(260, Math.max(120, params.duration ?? 220));
  const origin = params.origin ?? "top right";
  const start = params.start ?? 0.88;
  const y = params.y ?? -4;
  return {
    duration,
    easing: easeSpringSoft,
    css: (t, u) => {
      const scale = start + (1 - start) * t;
      const ty = u * y;
      return `opacity: ${Math.min(1, t * 1.5).toFixed(3)}; transform-origin: ${origin}; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function glassSheet(
  _node: Element,
  params: { duration?: number; distance?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(320, Math.max(150, params.duration ?? 280));
  const distance = params.distance ?? 42;
  return {
    duration,
    easing: easeSpringSoft,
    css: (t, u) => {
      const scale = 0.985 + 0.015 * t;
      const ty = u * distance;
      return `opacity: ${Math.min(1, t * 1.5).toFixed(3)}; transform-origin: center bottom; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function fabPillMorph(
  _node: Element,
  params: { duration?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(300, Math.max(140, params.duration ?? 270));
  return {
    duration,
    easing: easeSpringSoft,
    css: (t, u) => {
      const sx = 0.86 + 0.14 * t;
      const sy = 0.3 + 0.7 * t;
      const ty = u * 10;
      return `opacity: ${Math.min(1, t * 1.8).toFixed(3)}; transform-origin: center bottom; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${sx.toFixed(4)}, ${sy.toFixed(4)});`;
    },
  };
}

export function adaptiveOverlay(
  _node: Element,
  params: { isMobile?: boolean; duration?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  if (params.isMobile) {
    return glassSheet(_node, { duration: params.duration ?? 270, distance: 38 });
  }
  return modalScale(_node, { duration: params.duration ?? 210, y: 8, start: 0.955 });
}

export function drawerSlide(
  _node: Element,
  params: { side?: "right" | "left" | "bottom" | "top"; duration?: number; distance?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const side = params.side ?? "bottom";
  const duration = Math.min(280, Math.max(140, params.duration ?? 260));
  const distance = params.distance ?? 38;
  return {
    duration,
    easing: easeSpringSoft,
    css: (t, u) => {
      const offset = u * distance;
      let tx = 0;
      let ty = 0;
      if (side === "right") tx = offset;
      else if (side === "left") tx = -offset;
      else if (side === "bottom") ty = offset;
      else ty = -offset;
      return `opacity: ${Math.min(1, t * 1.45).toFixed(3)}; transform: translate3d(${tx.toFixed(2)}px, ${ty.toFixed(2)}px, 0);`;
    },
  };
}

export function popoverPop(
  _node: Element,
  params: { duration?: number; y?: number; start?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(200, Math.max(120, params.duration ?? 180));
  const y = params.y ?? 6;
  const start = params.start ?? 0.955;
  return {
    duration,
    easing: easeSpringSoft,
    css: (t, u) => {
      const scale = start + (1 - start) * t;
      const ty = u * y;
      return `opacity: ${Math.min(1, t * 1.4).toFixed(3)}; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function viewReveal(
  _node: Element,
  params: { duration?: number; y?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(200, Math.max(120, params.duration ?? 165));
  const y = params.y ?? 6;
  return {
    duration,
    easing: easeSnappy,
    css: (t, u) => `opacity: ${t}; transform: translate3d(0, ${(u * y).toFixed(2)}px, 0);`,
  };
}

export function adaptiveReaderPanel(
  _node: Element,
  params: { isMobile?: boolean; duration?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  if (params.isMobile) {
    return drawerSlide(_node, {
      side: "bottom",
      distance: 48,
      duration: params.duration ?? 240,
    });
  }
  return popoverPop(_node, {
    duration: params.duration ?? 180,
    y: -8,
    start: 0.96,
  });
}

export function tabSlide(
  _node: Element,
  params: { dir?: -1 | 0 | 1; axis?: "x" | "y"; duration?: number; distance?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const dir = params.dir ?? 0;
  if (dir === 0) {
    return viewReveal(_node, { duration: params.duration ?? 155, y: 6 });
  }
  const axis = params.axis ?? "x";
  const duration = Math.min(220, Math.max(140, params.duration ?? 180));
  const distance = params.distance ?? (axis === "y" ? 28 : 40);
  return {
    duration,
    easing: easeOutQuart,
    css: (t, u) => {
      const opacity = Math.min(1, 0.35 + t * 0.65);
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
  params: { duration?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(240, Math.max(120, params.duration ?? 220));
  return {
    duration,
    easing: easeSpringSoft,
    css: (t, u) => {
      const scale = 0.95 + 0.05 * t;
      return `opacity: ${Math.min(1, t * 1.45).toFixed(3)}; transform: translate3d(0, ${(u * 16).toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function badgePop(
  _node: Element,
  params: { duration?: number; start?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(200, Math.max(100, params.duration ?? 150));
  const start = Math.min(0.98, Math.max(0.5, params.start ?? 0.8));
  return {
    duration,
    easing: easeSpringSoft,
    css: (t) => {
      const scale = start + (1 - start) * t;
      return `opacity: ${t.toFixed(3)}; transform: scale(${scale.toFixed(4)});`;
    },
  };
}

export function collapseReveal(
  _node: Element,
  params: { duration?: number; y?: number; startScale?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(200, Math.max(120, params.duration ?? 170));
  const y = params.y ?? 6;
  const startScale = Math.min(1, Math.max(0.92, params.startScale ?? 0.985));
  return {
    duration,
    easing: easeSnappy,
    css: (t, u) => {
      const scale = startScale + (1 - startScale) * t;
      const ty = -u * y;
      return `opacity: ${t}; transform-origin: top center; transform: translate3d(0, ${ty.toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function itemExit(
  _node: Element,
  params: { duration?: number; scale?: number; y?: number } = {}
): TransitionConfig {
  if (prefersReducedMotion()) {
    return { duration: 0 };
  }
  const duration = Math.min(180, Math.max(100, params.duration ?? 140));
  const scaleStart = Math.min(1, Math.max(0.88, params.scale ?? 0.95));
  const y = params.y ?? 4;
  return {
    duration,
    easing: easeSnappy,
    css: (t, u) => {
      const scale = scaleStart + (1 - scaleStart) * t;
      return `opacity: ${t}; transform: translate3d(0, ${(u * y).toFixed(2)}px, 0) scale(${scale.toFixed(4)});`;
    },
  };
}

export function pressable(
  node: HTMLElement,
  enabled = true
): ActionReturn<boolean | undefined> {
  let active = enabled;
  let clearTimer: number | null = null;
  let confirmTimer: number | null = null;
  let pressed = false;
  let trackingPointerId: number | null = null;
  let startX = 0;
  let startY = 0;

  const clearConfirm = () => {
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
    delete node.dataset.pressPending;
  };

  const clearWillChange = () => {
    if (clearTimer !== null) {
      window.clearTimeout(clearTimer);
      clearTimer = null;
    }
    node.style.willChange = "";
  };

  const release = () => {
    trackingPointerId = null;
    clearConfirm();
    if (!pressed) return;
    pressed = false;
    delete node.dataset.pressed;
    if (clearTimer !== null) window.clearTimeout(clearTimer);
    clearTimer = window.setTimeout(clearWillChange, MOTION_DURATION.rebound + 40);
  };

  const engagePress = () => {
    if (clearTimer !== null) {
      window.clearTimeout(clearTimer);
      clearTimer = null;
    }
    pressed = true;
    delete node.dataset.pressPending;
    node.style.willChange = "transform";
    node.dataset.pressed = "true";
  };

  const onPointerDown = (e: PointerEvent) => {
    if (!active || prefersReducedMotion()) return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    if (node instanceof HTMLButtonElement && node.disabled) return;
    clearConfirm();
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
    }, PRESS_CONFIRM_DELAY_MS);
  };

  const onPointerMove = (e: PointerEvent) => {
    if (trackingPointerId !== e.pointerId) return;
    if (exceedsTouchSlop(startX, startY, e.clientX, e.clientY, TOUCH_SLOP_PX)) {
      release();
    }
  };

  const onTransitionEnd = (e: TransitionEvent) => {
    if (e.target === node && e.propertyName === "transform" && !pressed) {
      clearWillChange();
    }
  };

  node.addEventListener("pointerdown", onPointerDown, { passive: true });
  node.addEventListener("pointermove", onPointerMove, { passive: true });
  node.addEventListener("pointerup", release, { passive: true });
  node.addEventListener("pointercancel", release, { passive: true });
  node.addEventListener("pointerleave", release, { passive: true });
  node.addEventListener("transitionend", onTransitionEnd);

  return {
    update(nextEnabled?: boolean) {
      active = nextEnabled ?? true;
      if (!active) {
        release();
        clearWillChange();
      }
    },
    destroy() {
      release();
      clearWillChange();
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("pointermove", onPointerMove);
      node.removeEventListener("pointerup", release);
      node.removeEventListener("pointercancel", release);
      node.removeEventListener("pointerleave", release);
      node.removeEventListener("transitionend", onTransitionEnd);
    },
  };
}

export function pulseHighlight(node: HTMLElement | null): () => void {
  if (!node || prefersReducedMotion() || typeof node.animate !== "function") {
    return () => {};
  }
  const anim = node.animate(
    [
      { transform: "scale(1)", opacity: 1 },
      { transform: "scale(1.028)", opacity: 1, offset: 0.36 },
      { transform: "scale(1)", opacity: 1 },
    ],
    {
      duration: 260,
      easing: MOTION_EASING.springCss,
      fill: "none",
    }
  );
  return () => {
    try {
      anim.cancel();
    } catch {
    }
  };
}

export function createOverlayGuard(cooldownMs = 170) {
  let lockedUntil = 0;
  return {
    canAct(): boolean {
      return performance.now() >= lockedUntil;
    },
    lock(ms = cooldownMs): void {
      lockedUntil = performance.now() + (prefersReducedMotion() ? 0 : ms);
    },
    reset(): void {
      lockedUntil = 0;
    },
  };
}
