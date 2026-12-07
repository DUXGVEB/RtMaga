import assert from "node:assert/strict";
import test from "node:test";
import {
  BRAND_WORDMARK_DURATION_MS,
  BRAND_WORDMARK_EASING,
  BRAND_WORDMARK_KEYFRAMES,
  computeSplashFlipGeometry,
  createSplashReadyGate,
  formatSplashFlightTransform,
  isRectInViewport,
  isValidRect,
  resolveSplashExitStrategy,
  selectVisibleTargetRect,
  shouldReduceSplashMotion,
  SPLASH_EASING,
  SPLASH_TIMING,
} from "../src/lib/splashTransition.ts";

test("SPLASH_TIMING and SPLASH_EASING stay within choreography budgets", () => {
  assert.ok(SPLASH_TIMING.minHoldMs >= 250 && SPLASH_TIMING.minHoldMs <= 350);
  assert.ok(SPLASH_TIMING.flightDurationMs >= 380 && SPLASH_TIMING.flightDurationMs <= 450);
  assert.ok(SPLASH_TIMING.backdropDurationMs >= 280 && SPLASH_TIMING.backdropDurationMs <= 320);
  assert.ok(SPLASH_TIMING.handoffDurationMs >= 150 && SPLASH_TIMING.handoffDurationMs <= 180);
  assert.equal(
    SPLASH_TIMING.handoffDelayMs + SPLASH_TIMING.handoffDurationMs,
    SPLASH_TIMING.flightDurationMs
  );
  assert.ok(SPLASH_TIMING.backdropDelayMs > 0);
  assert.ok(
    SPLASH_TIMING.backdropDelayMs + SPLASH_TIMING.backdropDurationMs <=
      SPLASH_TIMING.flightDurationMs
  );
  assert.ok(SPLASH_TIMING.reducedFadeMs <= 150);
  assert.ok(SPLASH_TIMING.failsafeTimeoutMs <= 2000);
  assert.equal(SPLASH_EASING.flight, "cubic-bezier(0.22, 1, 0.36, 1)");
  assert.equal(BRAND_WORDMARK_DURATION_MS, 380);
  assert.equal(BRAND_WORDMARK_EASING, SPLASH_EASING.flight);
  assert.equal(BRAND_WORDMARK_KEYFRAMES.length, 3);
  assert.equal(BRAND_WORDMARK_KEYFRAMES[0].opacity, 0);
  assert.equal(BRAND_WORDMARK_KEYFRAMES[2].opacity, 1);
});

test("computeSplashFlipGeometry computes exact center-to-center dx, dy, and uniform scale", () => {
  // Desktop 1280x800: centered 96x96 splash -> top-left 32x32 sidebar logo
  const splash = { left: 592, top: 352, width: 96, height: 96 };
  const sidebarTarget = { left: 22, top: 22, width: 32, height: 32 };

  const geom = computeSplashFlipGeometry(splash, sidebarTarget);
  assert.ok(geom);
  // splash center = (640, 400); target center = (38, 38)
  assert.equal(geom.dx, -602);
  assert.equal(geom.dy, -362);
  assert.ok(Math.abs(geom.scale - 32 / 96) < 1e-9);

  // Mobile 390x844 with 44px status-bar safe-area inset -> 26x26 header logo
  const mobileSplash = { left: 147, top: 374, width: 96, height: 96 };
  const mobileTarget = { left: 14.5, top: 58.25, width: 26, height: 26 };

  const mobileGeom = computeSplashFlipGeometry(mobileSplash, mobileTarget);
  assert.ok(mobileGeom);
  assert.ok(Math.abs(mobileGeom.dx - (14.5 + 13 - (147 + 48))) < 1e-9);
  assert.ok(Math.abs(mobileGeom.dy - (58.25 + 13 - (374 + 48))) < 1e-9);
  assert.ok(Math.abs(mobileGeom.scale - 26 / 96) < 1e-9);

  // Left-handed mobile mode (logo on top-right) produces positive dx cleanly
  const leftHandedTarget = { left: 349.5, top: 58.25, width: 26, height: 26 };
  const lhGeom = computeSplashFlipGeometry(mobileSplash, leftHandedTarget);
  assert.ok(lhGeom);
  assert.ok(lhGeom.dx > 0);
  assert.ok(lhGeom.dy < 0);
});

test("computeSplashFlipGeometry rejects missing, zero-dimension, or non-finite rects", () => {
  const valid = { left: 100, top: 100, width: 96, height: 96 };
  assert.equal(computeSplashFlipGeometry(null, valid), null);
  assert.equal(computeSplashFlipGeometry(valid, null), null);
  assert.equal(computeSplashFlipGeometry(valid, { left: 0, top: 0, width: 0, height: 32 }), null);
  assert.equal(computeSplashFlipGeometry(valid, { left: 0, top: 0, width: 32, height: 0 }), null);
  assert.equal(computeSplashFlipGeometry({ left: 0, top: 0, width: 0, height: 0 }, valid), null);
  assert.equal(
    computeSplashFlipGeometry(valid, { left: Number.NaN, top: 10, width: 32, height: 32 }),
    null
  );
  assert.equal(
    computeSplashFlipGeometry(valid, { left: 10, top: 10, width: -10, height: 32 }),
    null
  );
  assert.equal(isValidRect({ left: 0, top: 0, width: Number.POSITIVE_INFINITY, height: 10 }), false);
});

test("formatSplashFlightTransform puts translate3d before scale for unscaled viewport delta", () => {
  const tf = formatSplashFlightTransform({ dx: -602.25, dy: -362.5, scale: 32 / 96 });
  assert.equal(tf, "translate3d(-602.25px, -362.50px, 0) scale(0.33333)");
  assert.ok(tf.indexOf("translate3d(") < tf.indexOf("scale("));
});

test("selectVisibleTargetRect skips display:none / hidden / zero-size / offscreen candidates", () => {
  const desktopCandidates = [
    { el: "sidebar", rect: { left: 22, top: 22, width: 32, height: 32 }, hidden: false },
    { el: "header", rect: { left: 0, top: 0, width: 0, height: 0 }, hidden: true },
  ];
  assert.equal(selectVisibleTargetRect(desktopCandidates, 1280, 800)?.el, "sidebar");

  const mobileCandidates = [
    { el: "sidebar", rect: { left: 0, top: 0, width: 0, height: 0 }, hidden: true },
    { el: "header", rect: { left: 14, top: 52, width: 26, height: 26 }, hidden: false },
  ];
  assert.equal(selectVisibleTargetRect(mobileCandidates, 390, 844)?.el, "header");

  // Reader route on cold boot (both hidden / absent) or off-viewport target -> null fallback
  assert.equal(selectVisibleTargetRect([], 390, 844), null);
  assert.equal(
    selectVisibleTargetRect(
      [{ el: "offscreen", rect: { left: -200, top: 20, width: 32, height: 32 }, hidden: false }],
      390,
      844
    ),
    null
  );
  assert.equal(
    isRectInViewport({ left: 10, top: 10, width: 20, height: 20 }, 0, 800),
    false
  );
});

test("reduced motion and exit strategy resolution handle all edge cases", () => {
  const geom = { dx: -200, dy: -300, scale: 0.33333 };

  assert.equal(shouldReduceSplashMotion(true, false), true);
  assert.equal(shouldReduceSplashMotion(false, true), true);
  assert.equal(shouldReduceSplashMotion(false, false), false);

  assert.equal(
    resolveSplashExitStrategy({ reduceMotion: true, supportsWaapi: true, geometry: geom }),
    "reduced"
  );
  assert.equal(
    resolveSplashExitStrategy({ reduceMotion: false, supportsWaapi: true, geometry: geom }),
    "flight"
  );
  assert.equal(
    resolveSplashExitStrategy({ reduceMotion: false, supportsWaapi: true, geometry: null }),
    "fallback"
  );
  assert.equal(
    resolveSplashExitStrategy({ reduceMotion: false, supportsWaapi: false, geometry: geom }),
    "fallback"
  );
});

test("createSplashReadyGate honors minimum hold, waits for init, and enforces failsafe timeout", async () => {
  // Fast init still respects minimum hold
  const startFast = Date.now();
  const fastGate = createSplashReadyGate({
    readyPromise: Promise.resolve(),
    minHoldMs: 45,
    failsafeTimeoutMs: 400,
  });
  const fastRes = await fastGate.promise;
  assert.deepEqual(fastRes, { timedOut: false, cancelled: false });
  assert.ok(Date.now() - startFast >= 30);

  // Reduced-motion skip bypasses minimum hold as soon as init resolves
  const startReduced = Date.now();
  const reducedGate = createSplashReadyGate({
    readyPromise: Promise.resolve(),
    minHoldMs: 250,
    failsafeTimeoutMs: 500,
    shouldSkipHold: () => true,
  });
  const reducedRes = await reducedGate.promise;
  assert.deepEqual(reducedRes, { timedOut: false, cancelled: false });
  assert.ok(Date.now() - startReduced < 120);

  // Stalled init force-dismisses via failsafe timeout
  const stalledPromise = new Promise<void>(() => {});
  const stalledGate = createSplashReadyGate({
    readyPromise: stalledPromise,
    minHoldMs: 20,
    failsafeTimeoutMs: 70,
  });
  const stalledRes = await stalledGate.promise;
  assert.deepEqual(stalledRes, { timedOut: true, cancelled: false });

  // Premature cancellation resolves immediately with cancelled: true
  const cancelGate = createSplashReadyGate({
    readyPromise: stalledPromise,
    minHoldMs: 500,
    failsafeTimeoutMs: 2000,
  });
  cancelGate.cancel();
  const cancelRes = await cancelGate.promise;
  assert.deepEqual(cancelRes, { timedOut: false, cancelled: true });
});
