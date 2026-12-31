import assert from "node:assert/strict";
import test from "node:test";
import { adaptiveReaderPanel, tabSlide } from "../src/lib/motion.ts";
import {
  accumulateScrollTarget,
  computeScrollDecayLambda,
  computeVerticalDynamicDim,
  createVerticalSmoothScroller,
  normalizeWheelDelta,
  smoothstep01,
  stepCriticallyDampedSpring,
  stepExponentialDecay,
  WHEEL_DELTA_LINE,
  WHEEL_DELTA_PAGE,
  WHEEL_DELTA_PIXEL,
} from "../src/lib/smoothReaderScroll.ts";

function createFakeRafClock() {
  let nowMs = 0;
  let nextId = 1;
  const queue = new Map<number, (ts: number) => void>();

  return {
    now: () => nowMs,
    raf: (cb: (ts: number) => void) => {
      const id = nextId++;
      queue.set(id, cb);
      return id;
    },
    cancelRaf: (id: number) => {
      queue.delete(id);
    },
    pendingCount: () => queue.size,
    stepFrame(dtMs: number) {
      nowMs += dtMs;
      const batch = Array.from(queue.entries());
      queue.clear();
      for (const [, cb] of batch) {
        cb(nowMs);
      }
    },
  };
}

test("normalizeWheelDelta handles pixel, line, and page modes plus trackpad classification", () => {
  const wheelPixel = normalizeWheelDelta({
    deltaX: 0,
    deltaY: 120,
    deltaMode: WHEEL_DELTA_PIXEL,
  });
  assert.equal(wheelPixel.dx, 0);
  assert.equal(wheelPixel.dy, 120);
  assert.equal(wheelPixel.isTrackpad, false);

  const wheelLine = normalizeWheelDelta({
    deltaX: 0,
    deltaY: 3,
    deltaMode: WHEEL_DELTA_LINE,
    lineHeightPx: 40,
  });
  assert.equal(wheelLine.dy, 120);
  assert.equal(wheelLine.isTrackpad, false);

  const wheelPage = normalizeWheelDelta({
    deltaX: -1,
    deltaY: 1,
    deltaMode: WHEEL_DELTA_PAGE,
    viewportWidth: 1000,
    viewportHeight: 800,
  });
  assert.equal(wheelPage.dx, -850);
  assert.equal(wheelPage.dy, 680);
  assert.equal(wheelPage.isTrackpad, false);

  assert.equal(
    normalizeWheelDelta({ deltaX: 0, deltaY: 12, deltaMode: WHEEL_DELTA_PIXEL }).isTrackpad,
    true
  );
  assert.equal(
    normalizeWheelDelta({ deltaX: 0, deltaY: 44.5, deltaMode: WHEEL_DELTA_PIXEL }).isTrackpad,
    true
  );
  assert.equal(
    normalizeWheelDelta({ deltaX: -10, deltaY: 18, deltaMode: WHEEL_DELTA_PIXEL }).isTrackpad,
    true
  );

  const sanitized = normalizeWheelDelta({
    deltaX: Number.NaN,
    deltaY: Number.POSITIVE_INFINITY,
    deltaMode: WHEEL_DELTA_PIXEL,
  });
  assert.equal(sanitized.dx, 0);
  assert.equal(sanitized.dy, 0);
});

test("stepExponentialDecay is frame-rate independent (60Hz vs 120Hz vs 240Hz) and monotone", () => {
  const initial = { current: 0, target: 600, active: true };
  const lambda = 14;

  let s60 = { ...initial };
  for (let i = 0; i < 6; i += 1) {
    s60 = stepExponentialDecay(s60, { dtMs: 100 / 6, lambda, min: 0, max: 2000 });
  }

  let s120 = { ...initial };
  for (let i = 0; i < 12; i += 1) {
    s120 = stepExponentialDecay(s120, { dtMs: 100 / 12, lambda, min: 0, max: 2000 });
  }

  let s240 = { ...initial };
  for (let i = 0; i < 24; i += 1) {
    s240 = stepExponentialDecay(s240, { dtMs: 100 / 24, lambda, min: 0, max: 2000 });
  }

  assert.ok(Math.abs(s60.current - s120.current) < 1e-6, `60Hz=${s60.current} vs 120Hz=${s120.current}`);
  assert.ok(Math.abs(s60.current - s240.current) < 1e-6, `60Hz=${s60.current} vs 240Hz=${s240.current}`);

  let cur = { ...initial };
  let prev = cur.current;
  for (let i = 0; i < 60 && cur.active; i += 1) {
    cur = stepExponentialDecay(cur, { dtMs: 16.67, lambda, min: 0, max: 2000 });
    assert.ok(cur.current >= prev && cur.current <= 600);
    prev = cur.current;
  }
  assert.equal(cur.active, false);
  assert.equal(cur.current, 600);

  const reduced = stepExponentialDecay(initial, {
    dtMs: 16.67,
    lambda,
    min: 0,
    max: 2000,
    reducedMotion: true,
  });
  assert.equal(reduced.active, false);
  assert.equal(reduced.current, 600);
});

test("accumulateScrollTarget accumulates consecutive deltas, enforces maxLeadPx, and clamps bounds", () => {
  let st = { current: 100, target: 100, active: false };
  st = accumulateScrollTarget(st, 150, 0, 1000, { maxLeadPx: 400 });
  assert.equal(st.target, 250);
  assert.equal(st.active, true);

  st = accumulateScrollTarget(st, 150, 0, 1000, { maxLeadPx: 400 });
  assert.equal(st.target, 400);

  st = accumulateScrollTarget(st, 250, 0, 1000, { maxLeadPx: 400 });
  assert.equal(st.target, 500);

  const clampedLow = accumulateScrollTarget({ current: 40, target: 40, active: false }, -200, 0, 1000);
  assert.equal(clampedLow.target, 0);

  const clampedHigh = accumulateScrollTarget({ current: 950, target: 950, active: false }, 300, 0, 1000);
  assert.equal(clampedHigh.target, 1000);

  const instant = accumulateScrollTarget({ current: 100, target: 100, active: false }, 220, 0, 1000, {
    reducedMotion: true,
  });
  assert.equal(instant.current, 320);
  assert.equal(instant.target, 320);
  assert.equal(instant.active, false);
});

test("stepCriticallyDampedSpring is frame-rate independent, zero-overshoot, and C1 continuous on reversal", () => {
  const start = { position: 0, velocity: 0, target: -820, active: true };
  const omega = 18;

  let s60 = { ...start };
  for (let i = 0; i < 6; i += 1) {
    s60 = stepCriticallyDampedSpring(s60, { dtMs: 100 / 6, omega });
  }
  let s120 = { ...start };
  for (let i = 0; i < 12; i += 1) {
    s120 = stepCriticallyDampedSpring(s120, { dtMs: 100 / 12, omega });
  }
  assert.ok(Math.abs(s60.position - s120.position) < 1e-6);
  assert.ok(Math.abs(s60.velocity - s120.velocity) < 1e-6);

  let cur = { ...start };
  for (let i = 0; i < 80 && cur.active; i += 1) {
    cur = stepCriticallyDampedSpring(cur, { dtMs: 16.67, omega });
    assert.ok(cur.position <= 0 && cur.position >= -820, `overshoot detected: ${cur.position}`);
  }
  assert.equal(cur.active, false);
  assert.equal(cur.position, -820);
  assert.equal(cur.velocity, 0);

  const midPos = s60.position;
  const midVel = s60.velocity;
  assert.ok(midPos < -100 && midVel < -500);
  const reversedNext = stepCriticallyDampedSpring(
    { position: midPos, velocity: midVel, target: 0, active: true },
    { dtMs: 1, omega }
  );
  assert.ok(Math.abs(reversedNext.position - midPos) < 15);
  assert.ok(reversedNext.velocity > midVel, "spring must decelerate negative velocity toward target 0");
});

test("createVerticalSmoothScroller converges cleanly and cancels immediately on resize, interrupt, or scrollbar jump", () => {
  const clock = createFakeRafClock();
  let scrollTop = 0;
  let blocked = false;
  let reduced = false;
  let settledCount = 0;

  const scroller = createVerticalSmoothScroller({
    getPosition: () => scrollTop,
    getBounds: () => ({ min: 0, max: 2000 }),
    applyPosition: (p) => {
      scrollTop = p;
    },
    isBlocked: () => blocked,
    isReducedMotion: () => reduced,
    onSettled: () => {
      settledCount += 1;
    },
    raf: clock.raf,
    cancelRaf: clock.cancelRaf,
    now: clock.now,
  });

  scroller.scrollBy(120, { lambda: 15 });
  scroller.scrollBy(120, { lambda: 15 });
  assert.equal(scroller.isActive(), true);
  assert.equal(scroller.getState().target, 240);

  clock.stepFrame(16.67);
  assert.ok(scrollTop > 0 && scrollTop < 240);

  blocked = true;
  const posAtResize = scrollTop;
  clock.stepFrame(16.67);
  assert.equal(scroller.isActive(), false);
  assert.equal(clock.pendingCount(), 0);
  assert.equal(scrollTop, posAtResize);

  scroller.scrollBy(200);
  assert.equal(scroller.isActive(), false);
  assert.equal(scrollTop, posAtResize);

  blocked = false;
  scroller.scrollTo(1200, { lambda: 14 });
  assert.equal(scroller.isActive(), true);
  clock.stepFrame(16.67);
  const afterOneFrame = scrollTop;
  assert.ok(afterOneFrame > posAtResize);

  scrollTop = 1800;
  const cancelledByScrollbar = scroller.notifyExternalScroll(scrollTop);
  assert.equal(cancelledByScrollbar, true);
  assert.equal(scroller.isActive(), false);
  assert.equal(clock.pendingCount(), 0);

  scroller.scrollBy(-400, { lambda: 14 });
  assert.equal(scroller.isActive(), true);
  scroller.cancel();
  assert.equal(scroller.isActive(), false);
  assert.equal(clock.pendingCount(), 0);

  reduced = true;
  const settledBefore = settledCount;
  scroller.scrollBy(-300);
  assert.equal(scroller.isActive(), false);
  assert.equal(clock.pendingCount(), 0);
  assert.equal(scrollTop, 1500);
  assert.equal(settledCount, settledBefore + 1);
});

test("computeVerticalDynamicDim interpolates continuously via smoothstep (monotone, bounded, zero snapping)", () => {
  assert.deepEqual(
    computeVerticalDynamicDim({
      pageTop: 2000,
      pageHeight: 900,
      viewportTop: 0,
      viewportHeight: 1000,
      dimEnabled: false,
      dimLevel: 80,
    }),
    { normalizedDistance: 0, brightness: 1, overlayOpacity: 0 }
  );

  const tallWebtoon = computeVerticalDynamicDim({
    pageTop: -1200,
    pageHeight: 4000,
    viewportTop: 0,
    viewportHeight: 1000,
    dimEnabled: true,
    dimLevel: 60,
  });
  assert.equal(tallWebtoon.brightness, 1);
  assert.equal(tallWebtoon.overlayOpacity, 0);

  const dimLevel = 70;
  const expectedMinBrightness = Number((1 - (dimLevel / 100) * 0.85).toFixed(4));
  let prevBrightness = expectedMinBrightness;

  for (let pageTop = 1000; pageTop >= 300; pageTop -= 10) {
    const res = computeVerticalDynamicDim({
      pageTop,
      pageHeight: 600,
      viewportTop: 0,
      viewportHeight: 1000,
      dimEnabled: true,
      dimLevel,
    });
    assert.ok(res.brightness >= expectedMinBrightness - 1e-4 && res.brightness <= 1);
    assert.ok(Math.abs(res.brightness + res.overlayOpacity - 1) < 1e-3);
    assert.ok(
      res.brightness >= prevBrightness - 1e-4,
      `non-monotone jump at pageTop=${pageTop}: ${prevBrightness} -> ${res.brightness}`
    );
    assert.ok(
      res.brightness - prevBrightness < 0.06,
      `abrupt brightness snap at pageTop=${pageTop}: delta=${res.brightness - prevBrightness}`
    );
    prevBrightness = res.brightness;
  }
  assert.equal(prevBrightness, 1);

  let prevLeave = 1;
  for (let pageTop = -100; pageTop >= -1200; pageTop -= 10) {
    const res = computeVerticalDynamicDim({
      pageTop,
      pageHeight: 600,
      viewportTop: 0,
      viewportHeight: 1000,
      dimEnabled: true,
      dimLevel,
    });
    assert.ok(res.brightness <= prevLeave + 1e-4);
    assert.ok(prevLeave - res.brightness < 0.06);
    assert.ok(res.brightness >= expectedMinBrightness - 1e-4);
    prevLeave = res.brightness;
  }
  assert.equal(prevLeave, expectedMinBrightness);
});

test("smoothstep01, speed-rate mappings, and desktop motion parity transitions stay well-behaved", () => {
  assert.equal(smoothstep01(-0.5), 0);
  assert.equal(smoothstep01(0), 0);
  assert.equal(smoothstep01(0.5), 0.5);
  assert.equal(smoothstep01(1), 1);
  assert.equal(smoothstep01(1.5), 1);

  for (let s = 1; s <= 10; s += 1) {
    assert.ok(computeScrollDecayLambda(s, true) > computeScrollDecayLambda(s, false));
  }
  assert.ok(computeScrollDecayLambda(10, false) > computeScrollDecayLambda(1, false));

  const dummyEl = {} as Element;
  const desktopPanel = adaptiveReaderPanel(dummyEl, { isMobile: false });
  assert.ok((desktopPanel.duration ?? 0) >= 340 && (desktopPanel.duration ?? 0) <= 460);
  const desktopCss = desktopPanel.css?.(0.5, 0.5) ?? "";
  assert.match(desktopCss, /opacity:/);
  assert.match(desktopCss, /translate3d\(/);
  assert.match(desktopCss, /scale\(/);

  const mobilePanel = adaptiveReaderPanel(dummyEl, { isMobile: true });
  const mobileCss = mobilePanel.css?.(0, 1) ?? "";
  assert.match(mobileCss, /translate3d\(0\.00px,\s*48\.00px,\s*0\)/);

  const vertTab = tabSlide(dummyEl, { dir: 1, axis: "y" });
  assert.match(vertTab.css?.(0, 1) ?? "", /translate3d\(0,\s*28\.00px,\s*0\)/);
  const horizTab = tabSlide(dummyEl, { dir: -1, axis: "x" });
  assert.match(horizTab.css?.(0, 1) ?? "", /translate3d\(-40\.00px,\s*0,\s*0\)/);
});
