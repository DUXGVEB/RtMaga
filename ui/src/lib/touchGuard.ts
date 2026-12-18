export const TOUCH_SLOP_PX = 10;
export const PRESS_CONFIRM_DELAY_MS = 55;
export const CLICK_SUPPRESS_WINDOW_MS = 420;

export const INTERACTIVE_BUTTON_SELECTOR =
  'button, [role="button"], [role="radio"], [role="tab"], [role="switch"], [role="menuitem"], a[href]';

export interface ActiveTouchPress<T = unknown> {
  pointerId: number;
  pointerType: string;
  target: T;
  startX: number;
  startY: number;
  confirmed: boolean;
  cancelled: boolean;
}

export interface SuppressedClickRecord<T = unknown> {
  target: T;
  untilMs: number;
}

/** Pure touch-slop displacement check: returns true when drag exceeds `slopPx`. */
export function exceedsTouchSlop(
  startX: number,
  startY: number,
  currentX: number,
  currentY: number,
  slopPx = TOUCH_SLOP_PX
): boolean {
  const dx = currentX - startX;
  const dy = currentY - startY;
  return dx * dx + dy * dy > slopPx * slopPx;
}

/**
 * Pure state tracker for global pointer-to-click disambiguation.
 * Ensures brief confirmation delay before visual press and cancels clicks when
 * pointer travel exceeds `TOUCH_SLOP_PX`, a `scroll` happens mid-press, or pointer cancels.
 */
export class TouchDisambiguationTracker<T = unknown> {
  private active: ActiveTouchPress<T> | null = null;
  private suppressed: SuppressedClickRecord<T> | null = null;

  beginPress(
    pointerId: number,
    pointerType: string,
    target: T,
    x: number,
    y: number
  ): ActiveTouchPress<T> {
    this.suppressed = null;
    this.active = {
      pointerId,
      pointerType,
      target,
      startX: x,
      startY: y,
      confirmed: pointerType === "mouse",
      cancelled: false,
    };
    return this.active;
  }

  confirmPress(pointerId: number): boolean {
    if (!this.active || this.active.pointerId !== pointerId || this.active.cancelled) {
      return false;
    }
    this.active.confirmed = true;
    return true;
  }

  movePress(pointerId: number, x: number, y: number, nowMs: number): boolean {
    if (!this.active || this.active.pointerId !== pointerId || this.active.cancelled) {
      return false;
    }
    if (exceedsTouchSlop(this.active.startX, this.active.startY, x, y, TOUCH_SLOP_PX)) {
      this.cancelActive(nowMs);
      return true;
    }
    return false;
  }

  notifyScroll(nowMs: number): boolean {
    if (!this.active || this.active.cancelled) return false;
    this.cancelActive(nowMs);
    return true;
  }

  endPress(
    pointerId: number,
    x: number,
    y: number,
    isCancel: boolean,
    nowMs: number
  ): { allowClick: boolean; target: T } | null {
    if (!this.active || this.active.pointerId !== pointerId) return null;
    const current = this.active;
    const moved =
      isCancel ||
      current.cancelled ||
      exceedsTouchSlop(current.startX, current.startY, x, y, TOUCH_SLOP_PX);

    this.active = null;
    if (moved) {
      this.suppressed = { target: current.target, untilMs: nowMs + CLICK_SUPPRESS_WINDOW_MS };
      return { allowClick: false, target: current.target };
    }
    return { allowClick: true, target: current.target };
  }

  shouldSuppressClick(target: T | null, nowMs: number, detail = 1): boolean {
    // Preserve keyboard / programmatic activation (`detail === 0`).
    if (detail === 0) return false;

    if (this.active?.cancelled) {
      this.active = null;
      this.suppressed = null;
      return true;
    }

    if (!this.suppressed) return false;
    const { target: suppressedTarget, untilMs } = this.suppressed;
    this.suppressed = null;
    if (nowMs > untilMs) return false;
    return target === null || target === suppressedTarget;
  }

  getActive(): ActiveTouchPress<T> | null {
    return this.active;
  }

  private cancelActive(nowMs: number) {
    if (!this.active) return;
    this.active.cancelled = true;
    this.active.confirmed = false;
    this.suppressed = {
      target: this.active.target,
      untilMs: nowMs + CLICK_SUPPRESS_WINDOW_MS,
    };
  }
}

const TOUCH_GUARD_EXEMPT_SELECTOR = "[data-no-touch-guard], [data-nav-dest]";

export function isTouchGuardExempt(rawTarget: unknown): boolean {
  if (!rawTarget || typeof rawTarget !== "object") return false;
  const candidate = rawTarget as { closest?: (selector: string) => unknown };
  if (typeof candidate.closest !== "function") return false;
  return Boolean(candidate.closest(TOUCH_GUARD_EXEMPT_SELECTOR));
}

export function shouldSuppressDocumentClick<T>(
  rawTarget: unknown,
  resolvedButton: T | null,
  tracker: TouchDisambiguationTracker<T>,
  nowMs: number,
  detail = 1
): boolean {
  if (isTouchGuardExempt(rawTarget)) return false;
  return tracker.shouldSuppressClick(resolvedButton, nowMs, detail);
}

function findInteractiveButton(rawTarget: EventTarget | null): HTMLElement | null {
  if (!(rawTarget instanceof Element)) return null;
  if (rawTarget.closest(TOUCH_GUARD_EXEMPT_SELECTOR)) return null;
  const el = rawTarget.closest(INTERACTIVE_BUTTON_SELECTOR);
  if (!(el instanceof HTMLElement)) return null;
  if (el.closest(TOUCH_GUARD_EXEMPT_SELECTOR)) return null;
  if ((el as HTMLButtonElement).disabled || el.getAttribute("aria-disabled") === "true") {
    return null;
  }
  return el;
}

/**
 * Installs a capture-phase document guard hardening all interactive buttons across RtMaga
 * against accidental taps during scrolling/swiping. Returns a teardown callback.
 */
export function installGlobalTouchClickGuard(): () => void {
  if (typeof document === "undefined" || typeof window === "undefined") {
    return () => {};
  }

  const tracker = new TouchDisambiguationTracker<HTMLElement>();
  let confirmTimer: number | null = null;
  let cancelFlagTimer: number | null = null;

  const clearConfirmTimer = () => {
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
  };

  const clearVisualState = (el: HTMLElement | null, markCancelled = false) => {
    clearConfirmTimer();
    if (!el) return;
    delete el.dataset.pressPending;
    delete el.dataset.pressed;
    if (markCancelled) {
      el.dataset.pressCancelled = "true";
      if (cancelFlagTimer !== null) window.clearTimeout(cancelFlagTimer);
      cancelFlagTimer = window.setTimeout(() => {
        cancelFlagTimer = null;
        delete el.dataset.pressCancelled;
      }, 220);
    }
  };

  const onPointerDown = (e: PointerEvent) => {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    const prev = tracker.getActive();
    if (prev) clearVisualState(prev.target);

    const btn = findInteractiveButton(e.target);
    if (!btn) return;

    const entry = tracker.beginPress(e.pointerId, e.pointerType, btn, e.clientX, e.clientY);
    delete btn.dataset.pressCancelled;

    if (entry.confirmed) {
      btn.dataset.pressed = "true";
      return;
    }

    btn.dataset.pressPending = "true";
    confirmTimer = window.setTimeout(() => {
      confirmTimer = null;
      if (tracker.confirmPress(e.pointerId)) {
        delete btn.dataset.pressPending;
        btn.dataset.pressed = "true";
      }
    }, PRESS_CONFIRM_DELAY_MS);
  };

  const onPointerMove = (e: PointerEvent) => {
    const active = tracker.getActive();
    if (!active || active.pointerId !== e.pointerId) return;
    if (tracker.movePress(e.pointerId, e.clientX, e.clientY, Date.now())) {
      clearVisualState(active.target, true);
    }
  };

  const onPointerEnd = (e: PointerEvent) => {
    const active = tracker.getActive();
    if (!active || active.pointerId !== e.pointerId) return;
    const res = tracker.endPress(
      e.pointerId,
      e.clientX,
      e.clientY,
      e.type === "pointercancel",
      Date.now()
    );
    if (res) {
      if (
        res.allowClick &&
        !res.target.dataset.springPress &&
        res.target.dataset.pressed !== "true"
      ) {
        clearConfirmTimer();
        delete res.target.dataset.pressPending;
        res.target.dataset.pressed = "true";
        window.setTimeout(() => {
          delete res.target.dataset.pressed;
        }, 110);
      } else {
        clearVisualState(res.target, !res.allowClick);
      }
    }
  };

  const onScrollCapture = () => {
    const active = tracker.getActive();
    if (!active) return;
    if (tracker.notifyScroll(Date.now())) {
      clearVisualState(active.target, true);
    }
  };

  const onClickCapture = (e: MouseEvent) => {
    const btn = findInteractiveButton(e.target);
    if (shouldSuppressDocumentClick(e.target, btn, tracker, Date.now(), e.detail)) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  };

  document.addEventListener("pointerdown", onPointerDown, { capture: true, passive: true });
  document.addEventListener("pointermove", onPointerMove, { capture: true, passive: true });
  document.addEventListener("pointerup", onPointerEnd, { capture: true, passive: true });
  document.addEventListener("pointercancel", onPointerEnd, { capture: true, passive: true });
  window.addEventListener("scroll", onScrollCapture, { capture: true, passive: true });
  document.addEventListener("click", onClickCapture, { capture: true });

  return () => {
    clearConfirmTimer();
    if (cancelFlagTimer !== null) {
      window.clearTimeout(cancelFlagTimer);
      cancelFlagTimer = null;
    }
    const active = tracker.getActive();
    if (active) clearVisualState(active.target);
    document.removeEventListener("pointerdown", onPointerDown, true);
    document.removeEventListener("pointermove", onPointerMove, true);
    document.removeEventListener("pointerup", onPointerEnd, true);
    document.removeEventListener("pointercancel", onPointerEnd, true);
    window.removeEventListener("scroll", onScrollCapture, true);
    document.removeEventListener("click", onClickCapture, true);
  };
}
