import { writable } from 'svelte/store';

/* ------------------------------------------------------------------ */
/*  Tiện ích                                                           */
/* ------------------------------------------------------------------ */

const clamp = (v: number, min: number, max: number) =>
  Math.min(max, Math.max(min, v));

const easeInOutCubic = (t: number) =>
  t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;

const easeOutCubic = (t: number) => 1 - Math.pow(1 - t, 3);

/** Lưu giá trị số vào localStorage (WebView của Tauri trên Android có hỗ trợ). */
function persistedNumber(key: string, fallback: number) {
  let init = fallback;
  try {
    const raw = localStorage.getItem(key);
    if (raw !== null && Number.isFinite(Number(raw))) init = Number(raw);
  } catch {
    /* bỏ qua */
  }
  const store = writable(init);
  store.subscribe((v) => {
    try {
      localStorage.setItem(key, String(v));
    } catch {
      /* bỏ qua */
    }
  });
  return store;
}

/** Tốc độ cuộn khi nhấn giữ, đơn vị px/giây. Dùng cho slider trong màn Cài đặt. */
export const scrollSpeed = persistedNumber('reader.scrollSpeed', 120);

/** Bật/tắt vùng cạnh (nhấn = sang trang, giữ = cuộn liên tục). 1 = bật. */
const edgeScrollFlag = persistedNumber('reader.edgeScroll', 1);
export const edgeScrollEnabled = {
  subscribe: (run: (v: boolean) => void) => edgeScrollFlag.subscribe((v) => run(v !== 0)),
  set: (on: boolean) => edgeScrollFlag.set(on ? 1 : 0)
};

/* ------------------------------------------------------------------ */
/*  Engine: một nơi duy nhất điều khiển scrollTop                      */
/* ------------------------------------------------------------------ */

export type Boundary = 'start' | 'end';

export interface SmoothScrollerOptions {
  /** Gọi khi chạm đầu/cuối nội dung. Dùng để chuyển chương. */
  onBoundary?: (edge: Boundary) => void;
}

export class SmoothScroller {
  private getEl: () => HTMLElement | null | undefined;
  private opts: SmoothScrollerOptions;

  private raf = 0;
  private mode: 'idle' | 'page' | 'hold' = 'idle';

  /** Vị trí cuộn dạng số thực. Tránh bị làm tròn khi tốc độ chậm. */
  private pos = 0;
  private lastSet = 0;
  private pageTarget = 0;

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

  private maxScroll(el: HTMLElement) {
    return Math.max(0, el.scrollHeight - el.clientHeight);
  }

  private apply(el: HTMLElement, v: number) {
    this.pos = v;
    this.lastSet = v;
    el.scrollTop = v;
  }

  /** Trả về true nếu có thứ khác đã cuộn (người dùng vuốt, code khác...). */
  private syncExternal(el: HTMLElement): boolean {
    if (Math.abs(el.scrollTop - this.lastSet) > 1.5) {
      this.pos = el.scrollTop;
      this.lastSet = el.scrollTop;
      return true;
    }
    return false;
  }

  stop() {
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.mode = 'idle';
  }

  /**
   * Sang trang mượt. Nhấn liên tiếp sẽ cộng dồn: nhấn 3 lần nhanh = 3 trang,
   * chuyển động không bị khựng.
   */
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
      // Đã ở sát đầu/cuối
      if (!chaining) this.opts.onBoundary?.(dir > 0 ? 'end' : 'start');
      return;
    }

    this.pageTarget = target;
    this.mode = 'page';
    cancelAnimationFrame(this.raf);

    const from = this.pos;
    // Nhấn đầu tiên: êm đầu êm cuối. Nhấn nối tiếp: đã đang chạy nên chỉ cần êm cuối.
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

  /** Cuộn liên tục theo tốc độ (px/giây) cho đến khi gọi stop(). */
  startHold(dir: 1 | -1, getSpeed: () => number) {
    const el = this.el;
    if (!el) return;

    this.stop();
    this.mode = 'hold';
    this.pos = el.scrollTop;
    this.lastSet = this.pos;

    let last = 0;
    const frame = (now: number) => {
      const el = this.el;
      if (!el || this.mode !== 'hold') return;
      if (!last) last = now;
      // Giới hạn dt để không bị nhảy vọt khi máy bị giật
      const dt = Math.min(now - last, 50) / 1000;
      last = now;

      this.syncExternal(el);
      const max = this.maxScroll(el);
      const next = clamp(this.pos + dir * getSpeed() * dt, 0, max);
      this.apply(el, next);

      if ((dir > 0 && next >= max) || (dir < 0 && next <= 0)) {
        this.stop();
        this.opts.onBoundary?.(dir > 0 ? 'end' : 'start');
        return;
      }
      this.raf = requestAnimationFrame(frame);
    };
    this.raf = requestAnimationFrame(frame);
  }
}

/* ------------------------------------------------------------------ */
/*  Svelte action: gắn vào vùng cảm ứng ở sát cạnh                     */
/* ------------------------------------------------------------------ */

export interface EdgeGestureOptions {
  engine: SmoothScroller;
  /** 1 = cuộn xuống (đọc tiếp), -1 = cuộn lên (đọc lại) */
  direction: 1 | -1;
  /** Tốc độ gốc khi nhấn giữ (px/giây). Mặc định 120. */
  speed?: number;
  /** Giữ lâu hơn mức này (ms) thì tính là nhấn giữ. Mặc định 280. */
  holdDelay?: number;
  /** Đang giữ, trượt ngón lên = nhanh hơn, xuống = chậm hơn. Mặc định bật. */
  dragToAdjust?: boolean;
  /** Phần chồng lên nhau khi sang trang, 0..0.5. Mặc định 0.06. */
  pageOverlap?: number;
  /** Thời gian sang trang (ms). Mặc định 360. */
  pageDuration?: number;
  /** Rung nhẹ khi bắt đầu giữ. Mặc định bật. */
  haptics?: boolean;
  onHoldChange?: (info: { holding: boolean; speed: number }) => void;
}

const MOVE_SLOP = 10; // px: ngón xê dịch quá mức này trước khi giữ đủ lâu thì hủy cử chỉ
const DRAG_STEP = 120; // px trượt để tốc độ x2

export function edgeGesture(node: HTMLElement, initial: EdgeGestureOptions) {
  let o = initial;

  let pointerId: number | null = null;
  let timer = 0;
  let startX = 0;
  let startY = 0;
  let lastY = 0;
  let anchorY = 0;
  let moved = false;
  let holding = false;
  let mult = 1; // hệ số tốc độ khi trượt ngón

  const speed = () => (o.speed ?? 120) * mult;

  const finish = () => {
    window.clearTimeout(timer);
    if (holding) {
      o.engine.stop();
      holding = false;
      o.onHoldChange?.({ holding: false, speed: speed() });
    }
    pointerId = null;
    mult = 1;
    moved = false;
  };

  const onHold = () => {
    holding = true;
    anchorY = lastY;
    if (o.haptics ?? true) navigator.vibrate?.(15);
    o.engine.startHold(o.direction, speed);
    o.onHoldChange?.({ holding: true, speed: speed() });
  };

  const down = (e: PointerEvent) => {
    if (pointerId !== null) return; // bỏ qua ngón thứ hai
    if (e.pointerType === 'mouse' && e.button !== 0) return;

    pointerId = e.pointerId;
    node.setPointerCapture(e.pointerId);
    startX = e.clientX;
    startY = lastY = e.clientY;
    moved = false;
    mult = 1;
    timer = window.setTimeout(onHold, o.holdDelay ?? 280);
  };

  const move = (e: PointerEvent) => {
    if (e.pointerId !== pointerId) return;
    lastY = e.clientY;

    if (!holding) {
      if (Math.hypot(e.clientX - startX, e.clientY - startY) > MOVE_SLOP) {
        moved = true; // không còn là tap
        window.clearTimeout(timer); // cũng không thành hold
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
    const isTap = !holding && !moved && e.type === 'pointerup';
    finish();
    if (isTap) {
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

/**
 * Gắn vào vùng nội dung: người dùng tự vuốt/chạm thì dừng ngay mọi chuyển động tự động.
 */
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
