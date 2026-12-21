import { writable } from 'svelte/store';

const clamp = (v: number, min: number, max: number) =>
  Math.min(max, Math.max(min, v));

const easeInOutCubic = (t: number) =>
  t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;

const easeOutCubic = (t: number) => 1 - Math.pow(1 - t, 3);

function persistedNumber(key: string, fallback: number) {
  let init = fallback;
  try {
    const raw = localStorage.getItem(key);
    if (raw !== null && Number.isFinite(Number(raw))) init = Number(raw);
  } catch {
  }
  const store = writable(init);
  store.subscribe((v) => {
    try {
      localStorage.setItem(key, String(v));
    } catch {
    }
  });
  return store;
}

export const scrollSpeed = persistedNumber('reader.scrollSpeed', 120);

const handsFreeScrollFlag = persistedNumber('reader.handsFreeScroll', 0);
export const edgeScrollEnabled = {
  subscribe: (run: (v: boolean) => void) => handsFreeScrollFlag.subscribe((v) => run(v !== 0)),
  set: (on: boolean) => handsFreeScrollFlag.set(on ? 1 : 0)
};

const edgeHoldGestureFlag = persistedNumber('reader.edgeHoldGesture', 1);
export const edgeHoldGestureEnabled = {
  subscribe: (run: (v: boolean) => void) => edgeHoldGestureFlag.subscribe((v) => run(v !== 0)),
  set: (on: boolean) => edgeHoldGestureFlag.set(on ? 1 : 0)
};

export type Boundary = 'start' | 'end';

export interface SmoothScrollerOptions {
  onBoundary?: (edge: Boundary) => void;
}

export interface HoldScrollOptions {
  keepAliveAtBoundary?: boolean;
}

export class SmoothScroller {
  private getEl: () => HTMLElement | null | undefined;
  private opts: SmoothScrollerOptions;
  private raf = 0;
  private mode: 'idle' | 'page' | 'hold' | 'fling' = 'idle';
  private pos = 0;
  private lastSet = 0;
  private pageTarget = 0;
  private paused = false;
  private atBoundary = false;
  private lastApplyTs = 0;
  private holdConfig: {
    dir: 1 | -1;
    getSpeed: () => number;
    keepAliveAtBoundary: boolean;
  } | null = null;

  constructor(
    getEl: () => HTMLElement | null | undefined,
    opts: SmoothScrollerOptions = {}
  ) {
    this.getEl = getEl;
    this.opts = opts;
  }

  private get el(): HTMLElement | null {
    return this.getEl() ?? null;
  }

  private nowMs(): number {
    return typeof performance !== 'undefined' ? performance.now() : Date.now();
  }

  private maxScroll(el: HTMLElement) {
    return Math.max(0, el.scrollHeight - el.clientHeight);
  }

  private apply(el: HTMLElement, v: number) {
    this.pos = v;
    this.lastSet = v;
    this.lastApplyTs = this.nowMs();
    el.scrollTop = v;
  }

  private syncExternal(el: HTMLElement): boolean {
    if (Math.abs(el.scrollTop - this.lastSet) > 1.5) {
      this.pos = el.scrollTop;
      this.lastSet = el.scrollTop;
      return true;
    }
    return false;
  }

  isHolding(): boolean {
    return this.mode === 'hold';
  }

  isRunning(): boolean {
    return this.mode === 'hold' && !this.paused;
  }

  isProgrammaticScroll(windowMs = 96): boolean {
    return (
      (this.mode === 'hold' || this.mode === 'page' || this.mode === 'fling') &&
      !this.paused &&
      this.lastApplyTs > 0 &&
      this.nowMs() - this.lastApplyTs <= windowMs
    );
  }

  scrollBy(deltaY: number) {
    const el = this.el;
    if (!el) return;
    if (this.mode !== 'idle') this.stop();
    const next = clamp(el.scrollTop + deltaY, 0, this.maxScroll(el));
    this.apply(el, next);
  }

  fling(velocityPxPerSec: number) {
    const el = this.el;
    if (!el || Math.abs(velocityPxPerSec) < 60) return;
    this.stop();
    this.mode = 'fling';
    this.pos = el.scrollTop;
    this.lastSet = this.pos;
    let v = clamp(velocityPxPerSec, -4800, 4800);
    let last = 0;

    const frame = (now: number) => {
      const targetEl = this.el;
      if (!targetEl || this.mode !== 'fling') return;
      if (!last) last = now;
      const dt = Math.min(now - last, 50) / 1000;
      last = now;

      this.syncExternal(targetEl);
      const max = this.maxScroll(targetEl);
      const next = clamp(this.pos + v * dt, 0, max);
      if (Math.abs(next - this.pos) > 0.001) {
        this.apply(targetEl, next);
      }
      v *= Math.exp(-5.5 * dt);
      const hitEdge = (v > 0 && next >= max - 0.5) || (v < 0 && next <= 0.5);
      if (Math.abs(v) < 25 || hitEdge) {
        this.mode = 'idle';
        return;
      }
      this.raf = requestAnimationFrame(frame);
    };
    this.raf = requestAnimationFrame(frame);
  }

  setPaused(paused: boolean) {
    if (this.paused === paused) return;
    this.paused = paused;
    if (paused) {
      cancelAnimationFrame(this.raf);
      this.raf = 0;
      return;
    }
    if (this.mode === 'hold' && this.holdConfig) {
      const el = this.el;
      if (el) {
        this.pos = el.scrollTop;
        this.lastSet = this.pos;
      }
      this.atBoundary = false;
      this.runHoldLoop();
    }
  }

  stop() {
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.mode = 'idle';
    this.paused = false;
    this.atBoundary = false;
    this.holdConfig = null;
  }

  pageBy(
    dir: 1 | -1,
    { overlap = 0.06, duration = 360 }: { overlap?: number; duration?: number } = {}
  ) {
    const el = this.el;
    if (!el) return;

    const chaining = this.mode === 'page';
    if (chaining) {
      if (this.syncExternal(el)) this.pageTarget = this.pos;
    } else {
      this.stop();
      this.pos = el.scrollTop;
      this.lastSet = this.pos;
      this.pageTarget = this.pos;
    }

    const step = Math.max(1, el.clientHeight * (1 - overlap));
    const target = clamp(this.pageTarget + dir * step, 0, this.maxScroll(el));

    if (Math.abs(target - this.pageTarget) < 1) {
      if (!chaining) this.opts.onBoundary?.(dir > 0 ? 'end' : 'start');
      return;
    }

    this.pageTarget = target;
    cancelAnimationFrame(this.raf);

    const reducedMotion =
      typeof document !== 'undefined' &&
      document.documentElement?.dataset?.reduceMotion === 'true';
    if (duration <= 0 || reducedMotion) {
      this.mode = 'idle';
      this.apply(el, target);
      return;
    }

    this.mode = 'page';
    const from = this.pos;
    const ease = chaining ? easeOutCubic : easeInOutCubic;
    let t0 = 0;

    const frame = (now: number) => {
      const el = this.el;
      if (!el || this.mode !== 'page') return;
      if (!t0) t0 = now;
      const t = clamp((now - t0) / duration, 0, 1);
      this.apply(el, from + (target - from) * ease(t));
      if (t < 1) this.raf = requestAnimationFrame(frame);
      else this.mode = 'idle';
    };
    this.raf = requestAnimationFrame(frame);
  }

  startHold(dir: 1 | -1, getSpeed: () => number, opts: HoldScrollOptions = {}) {
    const el = this.el;
    if (!el) return;

    this.stop();
    this.mode = 'hold';
    this.pos = el.scrollTop;
    this.lastSet = this.pos;
    this.holdConfig = {
      dir,
      getSpeed,
      keepAliveAtBoundary: opts.keepAliveAtBoundary ?? false
    };
    this.runHoldLoop();
  }

  startAutoScroll(getSpeed: () => number) {
    this.startHold(1, getSpeed, { keepAliveAtBoundary: true });
  }

  private runHoldLoop() {
    cancelAnimationFrame(this.raf);
    let last = 0;
    const frame = (now: number) => {
      const el = this.el;
      const cfg = this.holdConfig;
      if (!el || !cfg || this.mode !== 'hold' || this.paused) return;
      if (!last) last = now;
      const dt = Math.min(now - last, 50) / 1000;
      last = now;

      this.syncExternal(el);
      const max = this.maxScroll(el);
      if (max <= 0) {
        if (cfg.keepAliveAtBoundary) {
          this.raf = requestAnimationFrame(frame);
          return;
        }
        this.stop();
        return;
      }

      const speed = Math.max(0, cfg.getSpeed());
      const next = clamp(this.pos + cfg.dir * speed * dt, 0, max);
      if (Math.abs(next - this.pos) > 0.001) {
        this.apply(el, next);
      }

      const hitBoundary =
        (cfg.dir > 0 && next >= max - 0.5) || (cfg.dir < 0 && next <= 0.5);
      if (hitBoundary) {
        if (cfg.keepAliveAtBoundary) {
          if (!this.atBoundary) {
            this.atBoundary = true;
            this.opts.onBoundary?.(cfg.dir > 0 ? 'end' : 'start');
          }
          this.raf = requestAnimationFrame(frame);
          return;
        }
        this.stop();
        this.opts.onBoundary?.(cfg.dir > 0 ? 'end' : 'start');
        return;
      }

      this.atBoundary = false;
      this.raf = requestAnimationFrame(frame);
    };
    this.raf = requestAnimationFrame(frame);
  }
}

export interface EdgeGestureOptions {
  engine: SmoothScroller;
  direction: 1 | -1;
  speed?: number;
  holdDelay?: number;
  dragToAdjust?: boolean;
  pageOverlap?: number;
  pageDuration?: number;
  haptics?: boolean;
  onHoldChange?: (info: { holding: boolean; speed: number }) => void;
}

const MOVE_SLOP = 10;
const DRAG_STEP = 120;

export function edgeGesture(node: HTMLElement, initial: EdgeGestureOptions) {
  let o = initial;
  let pointerId: number | null = null;
  let timer = 0;
  let startX = 0;
  let startY = 0;
  let lastY = 0;
  let lastMoveTs = 0;
  let velocityY = 0;
  let anchorY = 0;
  let moved = false;
  let dragging = false;
  let holding = false;
  let mult = 1;

  const speed = () => (o.speed ?? 120) * mult;

  const finish = () => {
    window.clearTimeout(timer);
    timer = 0;
    if (holding) {
      o.engine.stop();
      holding = false;
      o.onHoldChange?.({ holding: false, speed: speed() });
    }
    if (pointerId !== null && typeof node.hasPointerCapture === 'function') {
      try {
        if (node.hasPointerCapture(pointerId)) {
          node.releasePointerCapture(pointerId);
        }
      } catch {
      }
    }
    pointerId = null;
    mult = 1;
    moved = false;
    dragging = false;
    velocityY = 0;
  };

  const onHold = () => {
    timer = 0;
    holding = true;
    anchorY = lastY;
    if ((o.haptics ?? true) && typeof navigator !== 'undefined') {
      navigator.vibrate?.(15);
    }
    o.engine.startHold(o.direction, speed);
    o.onHoldChange?.({ holding: true, speed: speed() });
  };

  const down = (e: PointerEvent) => {
    if (pointerId !== null) return;
    if (e.pointerType === 'mouse' && e.button !== 0) return;

    e.stopPropagation();
    pointerId = e.pointerId;
    try {
      node.setPointerCapture(e.pointerId);
    } catch {
    }
    startX = e.clientX;
    startY = lastY = e.clientY;
    lastMoveTs = typeof performance !== 'undefined' ? performance.now() : Date.now();
    velocityY = 0;
    moved = false;
    dragging = false;
    mult = 1;
    timer = window.setTimeout(onHold, o.holdDelay ?? 260);
  };

  const move = (e: PointerEvent) => {
    if (e.pointerId !== pointerId) return;
    const prevY = lastY;
    lastY = e.clientY;
    const now = typeof performance !== 'undefined' ? performance.now() : Date.now();

    if (!holding) {
      if (!moved && Math.hypot(e.clientX - startX, e.clientY - startY) > MOVE_SLOP) {
        moved = true;
        dragging = true;
        window.clearTimeout(timer);
        timer = 0;
      }
      if (dragging) {
        const dy = prevY - e.clientY;
        const dtSec = Math.max(1, now - lastMoveTs) / 1000;
        const instV = dy / dtSec;
        velocityY = velocityY * 0.35 + instV * 0.65;
        lastMoveTs = now;
        o.engine.scrollBy(dy);
      }
      return;
    }

    if (o.dragToAdjust ?? true) {
      const dy = e.clientY - anchorY;
      mult = clamp(Math.pow(2, -dy / DRAG_STEP), 0.25, 4);
      o.onHoldChange?.({ holding: true, speed: speed() });
    }
  };

  const up = (e: PointerEvent) => {
    if (e.pointerId !== pointerId) return;
    e.stopPropagation();
    const wasDragging = dragging;
    const releaseVelocity = velocityY;
    const isTap = !holding && !moved && e.type === 'pointerup';
    finish();
    if (wasDragging && e.type === 'pointerup' && Math.abs(releaseVelocity) > 60) {
      o.engine.fling(releaseVelocity);
    } else if (isTap) {
      o.engine.pageBy(o.direction, {
        overlap: o.pageOverlap,
        duration: o.pageDuration
      });
    }
  };

  const noMenu = (e: Event) => e.preventDefault();

  node.addEventListener('pointerdown', down);
  node.addEventListener('pointermove', move);
  node.addEventListener('pointerup', up);
  node.addEventListener('pointercancel', up);
  node.addEventListener('contextmenu', noMenu);

  return {
    update(next: EdgeGestureOptions) {
      o = next;
    },
    destroy() {
      finish();
      node.removeEventListener('pointerdown', down);
      node.removeEventListener('pointermove', move);
      node.removeEventListener('pointerup', up);
      node.removeEventListener('pointercancel', up);
      node.removeEventListener('contextmenu', noMenu);
    }
  };
}

export function stopOnUserInput(node: HTMLElement, engine: SmoothScroller) {
  const stop = () => engine.stop();
  node.addEventListener('touchstart', stop, { passive: true });
  node.addEventListener('wheel', stop, { passive: true });
  return {
    destroy() {
      node.removeEventListener('touchstart', stop);
      node.removeEventListener('wheel', stop);
    }
  };
}

export function pauseOnUserInput(node: HTMLElement, engine: SmoothScroller) {
  let touchActive = false;
  let resumeTimer = 0;

  const clearTimer = () => {
    if (resumeTimer) {
      window.clearTimeout(resumeTimer);
      resumeTimer = 0;
    }
  };

  const scheduleResume = (delayMs: number) => {
    clearTimer();
    resumeTimer = window.setTimeout(() => {
      resumeTimer = 0;
      if (!touchActive) {
        engine.setPaused(false);
      }
    }, delayMs);
  };

  const onTouchStart = () => {
    touchActive = true;
    clearTimer();
    engine.setPaused(true);
  };

  const onTouchEnd = () => {
    touchActive = false;
    scheduleResume(240);
  };

  const onWheel = () => {
    clearTimer();
    engine.setPaused(true);
    scheduleResume(280);
  };

  node.addEventListener('touchstart', onTouchStart, { passive: true });
  node.addEventListener('touchend', onTouchEnd, { passive: true });
  node.addEventListener('touchcancel', onTouchEnd, { passive: true });
  node.addEventListener('wheel', onWheel, { passive: true });

  return {
    destroy() {
      clearTimer();
      node.removeEventListener('touchstart', onTouchStart);
      node.removeEventListener('touchend', onTouchEnd);
      node.removeEventListener('touchcancel', onTouchEnd);
      node.removeEventListener('wheel', onWheel);
    }
  };
}
