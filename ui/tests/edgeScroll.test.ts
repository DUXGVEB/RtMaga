import assert from "node:assert/strict";
import { describe, it } from "node:test";

const storageMap = new Map<string, string>();
Object.defineProperty(globalThis, "localStorage", {
  configurable: true,
  value: {
    getItem: (k: string) => storageMap.get(k) ?? null,
    setItem: (k: string, v: string) => {
      storageMap.set(k, v);
    },
    removeItem: (k: string) => {
      storageMap.delete(k);
    },
  },
});

const rafQueue = new Map<number, FrameRequestCallback>();
let nextRafId = 1;
Object.defineProperty(globalThis, "requestAnimationFrame", {
  configurable: true,
  value: (cb: FrameRequestCallback) => {
    const id = nextRafId++;
    rafQueue.set(id, cb);
    return id;
  },
});
Object.defineProperty(globalThis, "cancelAnimationFrame", {
  configurable: true,
  value: (id: number) => {
    rafQueue.delete(id);
  },
});

function stepFrame(timestampMs: number) {
  const entries = [...rafQueue.entries()];
  rafQueue.clear();
  for (const [, cb] of entries) {
    cb(timestampMs);
  }
}

const { SmoothScroller, edgeHoldGestureEnabled, edgeScrollEnabled, scrollSpeed } = await import(
  "../src/lib/edgeScroll.ts"
);

describe("hands-free scroll reusing SmoothScroller", () => {
  it("defaults hands-free scroll to disabled and persists toggle and speed", () => {
    let enabledVal = true;
    const unsubEnabled = edgeScrollEnabled.subscribe((v) => {
      enabledVal = v;
    });
    assert.equal(enabledVal, false);
    edgeScrollEnabled.set(true);
    assert.equal(enabledVal, true);
    assert.equal(storageMap.get("reader.handsFreeScroll"), "1");
    edgeScrollEnabled.set(false);
    assert.equal(enabledVal, false);
    unsubEnabled();

    let speedVal = 0;
    const unsubSpeed = scrollSpeed.subscribe((v) => {
      speedVal = v;
    });
    assert.equal(speedVal, 120);
    scrollSpeed.set(240);
    assert.equal(speedVal, 240);
    assert.equal(storageMap.get("reader.scrollSpeed"), "240");
    unsubSpeed();
  });

  it("auto-scrolls continuously, responds to live speed updates, pauses and resumes cleanly, and continues when content grows", () => {
    const el = {
      scrollTop: 0,
      scrollHeight: 1000,
      clientHeight: 500,
    } as unknown as HTMLElement;

    let speed = 200;
    let endBoundaries = 0;
    const scroller = new SmoothScroller(() => el, {
      onBoundary: (edge) => {
        if (edge === "end") endBoundaries += 1;
      },
    });

    scroller.startAutoScroll(() => speed);
    assert.equal(scroller.isHolding(), true);
    assert.equal(scroller.isRunning(), true);

    stepFrame(100);
    stepFrame(150);
    assert.ok(el.scrollTop > 9 && el.scrollTop < 11, `expected ~10px step, got ${el.scrollTop}`);
    assert.equal(scroller.isProgrammaticScroll(), true);

    speed = 400;
    stepFrame(200);
    assert.ok(el.scrollTop > 29 && el.scrollTop < 31, `expected ~30px total, got ${el.scrollTop}`);

    scroller.setPaused(true);
    assert.equal(scroller.isHolding(), true);
    assert.equal(scroller.isRunning(), false);
    assert.equal(scroller.isProgrammaticScroll(), false);
    const pausedTop = el.scrollTop;
    stepFrame(250);
    assert.equal(el.scrollTop, pausedTop);

    el.scrollTop = 495;
    scroller.setPaused(false);
    assert.equal(scroller.isRunning(), true);
    stepFrame(300);
    stepFrame(350);
    assert.equal(el.scrollTop, 500);
    assert.equal(endBoundaries, 1);

    stepFrame(400);
    assert.equal(endBoundaries, 1);

    Object.assign(el, { scrollHeight: 1400 });
    stepFrame(450);
    assert.ok(el.scrollTop > 500, `expected scroll to resume after height growth, got ${el.scrollTop}`);

    scroller.stop();
    assert.equal(scroller.isHolding(), false);
    assert.equal(scroller.isRunning(), false);
  });

  it("defaults edge tap-and-hold gesture to enabled, persists toggle, and supports animated and instant page turns", () => {
    let gestureVal = false;
    const unsub = edgeHoldGestureEnabled.subscribe((v) => {
      gestureVal = v;
    });
    assert.equal(gestureVal, true);
    edgeHoldGestureEnabled.set(false);
    assert.equal(gestureVal, false);
    assert.equal(storageMap.get("reader.edgeHoldGesture"), "0");
    edgeHoldGestureEnabled.set(true);
    assert.equal(gestureVal, true);
    unsub();

    const el = {
      scrollTop: 0,
      scrollHeight: 2500,
      clientHeight: 500,
    } as unknown as HTMLElement;
    const scroller = new SmoothScroller(() => el);

    scroller.pageBy(1, { overlap: 0.06, duration: 300 });
    stepFrame(100);
    stepFrame(250);
    assert.ok(el.scrollTop > 200 && el.scrollTop < 260, `expected mid-animation page scroll, got ${el.scrollTop}`);
    stepFrame(400);
    assert.equal(Math.round(el.scrollTop), 470);

    scroller.pageBy(1, { overlap: 0.06, duration: 0 });
    assert.equal(Math.round(el.scrollTop), 940);

    scroller.scrollBy(60);
    assert.equal(Math.round(el.scrollTop), 1000);

    scroller.fling(800);
    stepFrame(500);
    stepFrame(550);
    assert.ok(el.scrollTop > 1030, `expected fling scroll advance, got ${el.scrollTop}`);
    scroller.stop();
  });
});
