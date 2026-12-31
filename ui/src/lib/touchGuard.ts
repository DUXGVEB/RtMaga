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

export function shouldScrollCancelPress(scrollTarget: unknown, activeTarget: unknown): boolean {
  if (!activeTarget) return false;
  if (typeof window !== "undefined" && scrollTarget === window) return true;
  if (typeof document !== "undefined" && scrollTarget === document) return true;
  if (
    scrollTarget &&
    typeof scrollTarget === "object" &&
    "contains" in scrollTarget &&
    typeof (scrollTarget as { contains?: unknown }).contains === "function"
  ) {
    return Boolean((scrollTarget as { contains: (n: unknown) => boolean }).contains(activeTarget));
  }
  return false;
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

export function installGlobalTouchClickGuard(): () => void {
  if (typeof document === "undefined" || typeof window === "undefined") {
    return () => {};
  }

  const tracker = new TouchDisambiguationTracker<HTMLElement>();
  let confirmTimer: number | null = null;
  let cancelFlagTimer: number | null = null;
  let tapFlashTimer: number | null = null;
  let tapFlashTarget: HTMLElement | null = null;
  let kbPointerId: number | null = null;
  let kbPointerStartX = 0;
  let kbPointerStartY = 0;
  let kbPointerMoved = false;
  let kbShouldBlurOnTap = false;

  const isTextInputEl = (el: Element | null): el is HTMLInputElement | HTMLTextAreaElement =>
    el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement;

  const blurActiveTextInput = (el: HTMLInputElement | HTMLTextAreaElement) => {
    if (el.hasAttribute("data-flex-inline-input")) return;
    el.blur();
  };

  const managesOwnPressVisual = (el: HTMLElement): boolean =>
    el.dataset.springPress === "true";

  const clearConfirmTimer = () => {
    if (confirmTimer !== null) {
      window.clearTimeout(confirmTimer);
      confirmTimer = null;
    }
  };

  const clearTapFlash = () => {
    if (tapFlashTimer !== null) {
      window.clearTimeout(tapFlashTimer);
      tapFlashTimer = null;
    }
    if (tapFlashTarget) {
      if (!managesOwnPressVisual(tapFlashTarget)) {
        delete tapFlashTarget.dataset.pressed;
      }
      tapFlashTarget = null;
    }
  };

  const clearVisualState = (el: HTMLElement | null, markCancelled = false) => {
    clearConfirmTimer();
    if (!el) return;
    if (tapFlashTarget === el) {
      clearTapFlash();
    }
    if (!managesOwnPressVisual(el) || markCancelled) {
      delete el.dataset.pressPending;
      delete el.dataset.pressed;
    }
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

    const focused = document.activeElement;
    if (isTextInputEl(focused) && !focused.hasAttribute("data-flex-inline-input")) {
      const targetEl = e.target instanceof Element ? e.target : null;
      if (!targetEl || !focused.contains(targetEl)) {
        kbPointerId = e.pointerId;
        kbPointerStartX = e.clientX;
        kbPointerStartY = e.clientY;
        kbPointerMoved = false;
        kbShouldBlurOnTap = !targetEl?.closest(
          'input, textarea, select, label, button, a[href], [role="button"], [role="option"], [data-keep-keyboard]'
        );
      } else {
        kbPointerId = null;
        kbShouldBlurOnTap = false;
      }
    } else {
      kbPointerId = null;
      kbShouldBlurOnTap = false;
    }

    const prev = tracker.getActive();
    if (prev) clearVisualState(prev.target);

    const btn = findInteractiveButton(e.target);
    if (!btn) return;
    if (tapFlashTarget && tapFlashTarget !== btn) {
      clearTapFlash();
    }

    const entry = tracker.beginPress(e.pointerId, e.pointerType, btn, e.clientX, e.clientY);
    delete btn.dataset.pressCancelled;

    if (managesOwnPressVisual(btn)) {
      return;
    }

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
    if (kbPointerId === e.pointerId && !kbPointerMoved) {
      if (exceedsTouchSlop(kbPointerStartX, kbPointerStartY, e.clientX, e.clientY, TOUCH_SLOP_PX)) {
        kbPointerMoved = true;
        kbShouldBlurOnTap = false;
        const focused = document.activeElement;
        if (isTextInputEl(focused)) {
          blurActiveTextInput(focused);
        }
      }
    }
    const active = tracker.getActive();
    if (!active || active.pointerId !== e.pointerId) return;
    if (tracker.movePress(e.pointerId, e.clientX, e.clientY, Date.now())) {
      clearVisualState(active.target, true);
    }
  };

  const onPointerEnd = (e: PointerEvent) => {
    if (kbPointerId === e.pointerId) {
      const shouldBlur = e.type === "pointerup" && !kbPointerMoved && kbShouldBlurOnTap;
      kbPointerId = null;
      kbPointerMoved = false;
      kbShouldBlurOnTap = false;
      if (shouldBlur) {
        const focused = document.activeElement;
        if (isTextInputEl(focused)) {
          blurActiveTextInput(focused);
        }
      }
    }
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
        !managesOwnPressVisual(res.target) &&
        res.target.dataset.pressed !== "true"
      ) {
        clearConfirmTimer();
        clearTapFlash();
        delete res.target.dataset.pressPending;
        res.target.dataset.pressed = "true";
        tapFlashTarget = res.target;
        tapFlashTimer = window.setTimeout(() => {
          tapFlashTimer = null;
          if (tapFlashTarget === res.target) {
            tapFlashTarget = null;
          }
          delete res.target.dataset.pressed;
        }, 110);
      } else {
        clearVisualState(res.target, !res.allowClick);
      }
    }
  };

  const onScrollCapture = (e: Event) => {
    const active = tracker.getActive();
    if (!active) return;
    if (!shouldScrollCancelPress(e.target, active.target)) return;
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

  const resetActivePressState = () => {
    kbPointerId = null;
    kbPointerMoved = false;
    kbShouldBlurOnTap = false;
    clearTapFlash();
    const active = tracker.getActive();
    if (active) {
      tracker.endPress(active.pointerId, active.startX, active.startY, true, Date.now());
      clearVisualState(active.target, false);
    }
  };

  const onVisibilityChange = () => {
    if (document.visibilityState === "hidden") {
      resetActivePressState();
    }
  };

  document.addEventListener("pointerdown", onPointerDown, { capture: true, passive: true });
  document.addEventListener("pointermove", onPointerMove, { capture: true, passive: true });
  document.addEventListener("pointerup", onPointerEnd, { capture: true, passive: true });
  document.addEventListener("pointercancel", onPointerEnd, { capture: true, passive: true });
  window.addEventListener("scroll", onScrollCapture, { capture: true, passive: true });
  window.addEventListener("blur", resetActivePressState, { passive: true });
  document.addEventListener("visibilitychange", onVisibilityChange, { passive: true });
  document.addEventListener("click", onClickCapture, { capture: true });

  return () => {
    clearConfirmTimer();
    clearTapFlash();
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
    window.removeEventListener("blur", resetActivePressState);
    document.removeEventListener("visibilitychange", onVisibilityChange);
    document.removeEventListener("click", onClickCapture, true);
  };
}
