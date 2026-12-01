import assert from "node:assert/strict";
import test from "node:test";
import { adaptiveReaderPanel, tabSlide } from "../src/lib/motion.ts";
import {
  accumulateScrollTarget,
  computeHorizontalDynamicDim,
  computeHorizontalSpringOmega,
  computeScrollDecayLambda,
  computeVerticalDynamicDim,
  createHorizontalSpringTrack,
  createVerticalSmoothScroller,
  normalizeWheelDelta,
  resolveHorizontalKeyStep,
  resolveHorizontalWheelProgress,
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
  // Discrete Windows mouse wheel notch (pixel mode)
  const wheelPixel = normalizeWheelDelta({
    deltaX: 0,
    deltaY: 120,
    deltaMode: WHEEL_DELTA_PIXEL,
  });
  assert.equal(wheelPixel.dx, 0);
  assert.equal(wheelPixel.dy, 120);
  assert.equal(wheelPixel.isTrackpad, false);

  // Discrete line mode (e.g., Firefox / Linux wheel = 3 lines * 40px)
  const wheelLine = normalizeWheelDelta({
    deltaX: 0,
    deltaY: 3,
    deltaMode: WHEEL_DELTA_LINE,
    lineHeightPx: 40,
  });
  assert.equal(wheelLine.dy, 120);
  assert.equal(wheelLine.isTrackpad, false);

  // Page mode (0.85 * viewport dimensions)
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

  // Precision trackpad: small pixel deltas, fractional deltas, or 2D diagonal scroll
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

  // Non-finite inputs sanitize safely
  const sanitized = normalizeWheelDelta({
    deltaX: Number.NaN,
    deltaY: Number.POSITIVE_INFINITY,
    deltaMode: WHEEL_DELTA_PIXEL,
  });
  assert.equal(sanitized.dx, 0);
  assert.equal(sanitized.dy, 0);
});

test("horizontal wheel and keyboard direction helpers respect LTR and RTL reading order", () => {
  // Vertical wheel maps down -> forward (+), up -> backward (-) in BOTH LTR and RTL
  assert.equal(resolveHorizontalWheelProgress({ dx: 0, dy: 100 }, "ltr"), 100);
  assert.equal(resolveHorizontalWheelProgress({ dx: 0, dy: 100 }, "rtl"), 100);
  assert.equal(resolveHorizontalWheelProgress({ dx: 0, dy: -100 }, "ltr"), -100);
  assert.equal(resolveHorizontalWheelProgress({ dx: 0, dy: -100 }, "rtl"), -100);

  // Horizontal wheel / trackpad swipe flips sign cleanly for RTL vs LTR
  assert.equal(resolveHorizontalWheelProgress({ dx: 80, dy: 5 }, "ltr"), 80);
  assert.equal(resolveHorizontalWheelProgress({ dx: -80, dy: 5 }, "ltr"), -80);
  assert.equal(resolveHorizontalWheelProgress({ dx: -80, dy: 5 }, "rtl"), 80);
  assert.equal(resolveHorizontalWheelProgress({ dx: 80, dy: 5 }, "rtl"), -80);

  // Keyboard ArrowLeft / ArrowRight respect LTR vs RTL
  assert.equal(resolveHorizontalKeyStep("ArrowRight", "ltr"), 1);
  assert.equal(resolveHorizontalKeyStep("ArrowLeft", "ltr"), -1);
  assert.equal(resolveHorizontalKeyStep("ArrowLeft", "rtl"), 1);
  assert.equal(resolveHorizontalKeyStep("ArrowRight", "rtl"), -1);

  // PageDown / PageUp / Space / Shift+Space
  assert.equal(resolveHorizontalKeyStep("PageDown", "rtl"), 1);
  assert.equal(resolveHorizontalKeyStep("PageUp", "ltr"), -1);
  assert.equal(resolveHorizontalKeyStep(" ", "rtl", false), 1);
  assert.equal(resolveHorizontalKeyStep(" ", "rtl", true), -1);
  assert.equal(resolveHorizontalKeyStep("Escape", "ltr"), 0);
});

test("stepExponentialDecay is frame-rate independent (60Hz vs 120Hz vs 240Hz) and monotone", () => {
  const initial = { current: 0, target: 600, active: true };
  const lambda = 14;

  // Simulate 100ms total at 60Hz (6 frames), 120Hz (12 frames), and 240Hz (24 frames)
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

  // Converges monotonically to target without overshoot
  let cur = { ...initial };
  let prev = cur.current;
  for (let i = 0; i < 60 && cur.active; i += 1) {
    cur = stepExponentialDecay(cur, { dtMs: 16.67, lambda, min: 0, max: 2000 });
    assert.ok(cur.current >= prev && cur.current <= 600);
    prev = cur.current;
  }
  assert.equal(cur.active, false);
  assert.equal(cur.current, 600);

  // Reduced motion snaps immediately in a single step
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

  // Exceeding maxLeadPx (100 + 400 = 500) caps lookahead cleanly
  st = accumulateScrollTarget(st, 250, 0, 1000, { maxLeadPx: 400 });
  assert.equal(st.target, 500);

  // Clamping at lower and upper scroll bounds
  const clampedLow = accumulateScrollTarget({ current: 40, target: 40, active: false }, -200, 0, 1000);
  assert.equal(clampedLow.target, 0);

  const clampedHigh = accumulateScrollTarget({ current: 950, target: 950, active: false }, 300, 0, 1000);
  assert.equal(clampedHigh.target, 1000);

  // Reduced motion jumps straight to clamped target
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

  // Frame-rate independence: 60Hz vs 120Hz over 100ms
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

  // Zero overshoot from rest all the way to settle
  let cur = { ...start };
  for (let i = 0; i < 80 && cur.active; i += 1) {
    cur = stepCriticallyDampedSpring(cur, { dtMs: 16.67, omega });
    assert.ok(cur.position <= 0 && cur.position >= -820, `overshoot detected: ${cur.position}`);
  }
  assert.equal(cur.active, false);
  assert.equal(cur.position, -820);
  assert.equal(cur.velocity, 0);

  // Mid-flight reversal preserves position and velocity continuity (zero discontinuity)
  const midPos = s60.position;
  const midVel = s60.velocity;
  assert.ok(midPos < -100 && midVel < -500);
  const reversedNext = stepCriticallyDampedSpring(
    { position: midPos, velocity: midVel, target: 0, active: true },
    { dtMs: 1, omega }
  );
  // Over 1ms, position moves continuously without jumping backward instantly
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

  // Accumulate two discrete wheel notches and animate smoothly
  scroller.scrollBy(120, { lambda: 15 });
  scroller.scrollBy(120, { lambda: 15 });
  assert.equal(scroller.isActive(), true);
  assert.equal(scroller.getState().target, 240);

  clock.stepFrame(16.67);
  assert.ok(scrollTop > 0 && scrollTop < 240);

  // Phase 1 resize anchor lock activates mid-flight -> immediate cancellation with zero drift!
  blocked = true;
  const posAtResize = scrollTop;
  clock.stepFrame(16.67);
  assert.equal(scroller.isActive(), false);
  assert.equal(clock.pendingCount(), 0);
  assert.equal(scrollTop, posAtResize);

  // Scroll calls while resize lock is active are ignored
  scroller.scrollBy(200);
  assert.equal(scroller.isActive(), false);
  assert.equal(scrollTop, posAtResize);

  // Unlock resize and verify external scrollbar jump cancels smooth animation immediately
  blocked = false;
  scroller.scrollTo(1200, { lambda: 14 });
  assert.equal(scroller.isActive(), true);
  clock.stepFrame(16.67);
  const afterOneFrame = scrollTop;
  assert.ok(afterOneFrame > posAtResize);

  // Simulate user grabbing the scrollbar and jumping straight to 1800
  scrollTop = 1800;
  const cancelledByScrollbar = scroller.notifyExternalScroll(scrollTop);
  assert.equal(cancelledByScrollbar, true);
  assert.equal(scroller.isActive(), false);
  assert.equal(clock.pendingCount(), 0);

  // Verify explicit cancel() on drag/touch stops immediately
  scroller.scrollBy(-400, { lambda: 14 });
  assert.equal(scroller.isActive(), true);
  scroller.cancel();
  assert.equal(scroller.isActive(), false);
  assert.equal(clock.pendingCount(), 0);

  // Verify reduced-motion instant fallback schedules zero rAF frames
  reduced = true;
  const settledBefore = settledCount;
  scroller.scrollBy(-300);
  assert.equal(scroller.isActive(), false);
  assert.equal(clock.pendingCount(), 0);
  assert.equal(scrollTop, 1500);
  assert.equal(settledCount, settledBefore + 1);
});

test("createHorizontalSpringTrack glides smoothly, snaps on resize/reduced-motion, and cancels cleanly", () => {
  const clock = createFakeRafClock();
  let visualX = 0;
  let lastActive = false;
  let blocked = false;
  let reduced = false;

  const track = createHorizontalSpringTrack({
    onFrame: (pos, active) => {
      visualX = pos;
      lastActive = active;
    },
    isBlocked: () => blocked,
    isReducedMotion: () => reduced,
    raf: clock.raf,
    cancelRaf: clock.cancelRaf,
    now: clock.now,
  });

  // Slide smoothly from 0 -> -800 (LTR next slide)
  track.animateTo(-800, { omega: 18 });
  assert.equal(track.isActive(), true);

  for (let i = 0; i < 40 && track.isActive(); i += 1) {
    clock.stepFrame(16.67);
  }
  assert.equal(track.isActive(), false);
  assert.equal(lastActive, false);
  assert.equal(visualX, -800);

  // Start sliding to -1600, then trigger resize lock mid-flight -> cancels cleanly
  track.animateTo(-1600, { omega: 18 });
  clock.stepFrame(16.67);
  assert.ok(visualX < -800 && visualX > -1600);
  const frozenX = visualX;
  blocked = true;
  clock.stepFrame(16.67);
  assert.equal(track.isActive(), false);
  assert.equal(visualX, frozenX);

  // snapTo overrides immediately even when unblocked
  blocked = false;
  track.snapTo(-2400);
  assert.equal(visualX, -2400);
  assert.equal(track.isActive(), false);

  // Reduced motion snaps instantaneously with zero rAF frames
  reduced = true;
  track.animateTo(-3200, { omega: 18 });
  assert.equal(visualX, -3200);
  assert.equal(track.isActive(), false);
  assert.equal(clock.pendingCount(), 0);
});

test("computeVerticalDynamicDim interpolates continuously via smoothstep (monotone, bounded, zero snapping)", () => {
  // Disabled or level 0 always stays full brightness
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

  // Tall webtoon strip spanning far above & below focal band remains 100% bright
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

  // Sweep a 600px page smoothly upward from far below viewport (top=1200) into focal band (top=300)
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
    // Bounded strictly within [expectedMinBrightness, 1]
    assert.ok(res.brightness >= expectedMinBrightness - 1e-4 && res.brightness <= 1);
    assert.ok(Math.abs(res.brightness + res.overlayOpacity - 1) < 1e-3);
    // Monotone non-decreasing as page enters focal band
    assert.ok(
      res.brightness >= prevBrightness - 1e-4,
      `non-monotone jump at pageTop=${pageTop}: ${prevBrightness} -> ${res.brightness}`
    );
    // Zero binary snapping: each 10px scroll step changes brightness smoothly by < 0.06
    assert.ok(
      res.brightness - prevBrightness < 0.06,
      `abrupt brightness snap at pageTop=${pageTop}: delta=${res.brightness - prevBrightness}`
    );
    prevBrightness = res.brightness;
  }
  assert.equal(prevBrightness, 1);

  // Sweep page upward OUT of focal band (pageTop from -100 down to -1200): monotone darkening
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

test("computeHorizontalDynamicDim interpolates symmetrically and smoothly across live slide travel", () => {
  const stride = 800;
  const dimLevel = 60;
  const minBright = Number((1 - (dimLevel / 100) * 0.85).toFixed(4));

  // Centered slide is full brightness
  assert.equal(
    computeHorizontalDynamicDim({
      offsetFromCenterPx: 0,
      stridePx: stride,
      dimEnabled: true,
      dimLevel,
    }).brightness,
    1
  );

  // Symmetric for left (-) and right (+) peeking slides
  const leftMid = computeHorizontalDynamicDim({
    offsetFromCenterPx: -400,
    stridePx: stride,
    dimEnabled: true,
    dimLevel,
  });
  const rightMid = computeHorizontalDynamicDim({
    offsetFromCenterPx: 400,
    stridePx: stride,
    dimEnabled: true,
    dimLevel,
  });
  assert.equal(leftMid.brightness, rightMid.brightness);
  assert.ok(leftMid.brightness > minBright && leftMid.brightness < 1);

  // Monotone smoothstep darkening from 0 -> stride with zero snapping
  let prev = 1;
  for (let offset = 0; offset <= stride; offset += 20) {
    const res = computeHorizontalDynamicDim({
      offsetFromCenterPx: offset,
      stridePx: stride,
      dimEnabled: true,
      dimLevel,
    });
    assert.ok(res.brightness <= prev + 1e-4);
    assert.ok(prev - res.brightness < 0.08);
    prev = res.brightness;
  }
  assert.equal(prev, minBright);
});

test("smoothstep01, speed-rate mappings, and desktop motion parity transitions stay well-behaved", () => {
  assert.equal(smoothstep01(-0.5), 0);
  assert.equal(smoothstep01(0), 0);
  assert.equal(smoothstep01(0.5), 0.5);
  assert.equal(smoothstep01(1), 1);
  assert.equal(smoothstep01(1.5), 1);

  // Trackpad decay rate stays snappier than discrete wheel across all speeds
  for (let s = 1; s <= 10; s += 1) {
    assert.ok(computeScrollDecayLambda(s, true) > computeScrollDecayLambda(s, false));
  }
  assert.ok(computeScrollDecayLambda(10, false) > computeScrollDecayLambda(1, false));
  assert.ok(computeHorizontalSpringOmega(10) > computeHorizontalSpringOmega(1));

  // Desktop parity transitions in motion.ts produce GPU-only transform + opacity CSS
  const dummyEl = {} as Element;
  const desktopPanel = adaptiveReaderPanel(dummyEl, { isMobile: false });
  assert.ok((desktopPanel.duration ?? 0) >= 120 && (desktopPanel.duration ?? 0) <= 200);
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
