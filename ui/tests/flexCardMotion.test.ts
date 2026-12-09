import assert from "node:assert/strict";
import test from "node:test";
import {
  FLEX_MORPH_SPRING,
  FLEX_TILT_MAX_DEG,
  FLEX_UNDERLYING_MAX_SCRIM_OPACITY,
  FLEX_UNDERLYING_MIN_SCALE,
  computeChromaticAberration,
  computeCoupledCardTilt,
  computeDynamicMetaballK,
  computeFlipMorphTransform,
  computeFlipOpacity,
  computePointerTiltTarget,
  computeSlideUpTransform,
  computeSpecularGlare,
  computeUnderlyingDetailsState,
  createDynamicIslandState,
  createGyroTiltState,
  createSettledDynamicIslandFrame,
  easeBalanced,
  evaluateCoverDragGesture,
  formatCardTiltTransformCss,
  polynomialSmin,
  buildSquircleClipPathCss,
  stepDynamicIsland,
  stepGyroTilt,
  stepSpring,
  type RectLike,
  type SpringState,
} from "../src/lib/flexCardMotion.ts";

test("stepSpring converges cleanly from 0 -> 1 and 1 -> 0 across 60Hz and 120Hz frame rates", () => {
  for (const hz of [60, 120]) {
    const dt = 1 / hz;

    // Open: 0 -> 1
    let openState: SpringState = { value: 0, velocity: 0 };
    let openSettled = false;
    for (let i = 0; i < hz * 2; i += 1) {
      const next = stepSpring(
        openState,
        1,
        dt,
        FLEX_MORPH_SPRING.stiffness,
        FLEX_MORPH_SPRING.damping
      );
      openState = { value: next.value, velocity: next.velocity };
      if (next.settled) {
        openSettled = true;
        break;
      }
    }
    assert.equal(openSettled, true, `open spring must settle within 2s at ${hz}Hz`);
    assert.equal(openState.value, 1);
    assert.equal(openState.velocity, 0);

    // Close: 1 -> 0
    let closeState: SpringState = { value: 1, velocity: 0 };
    let closeSettled = false;
    for (let i = 0; i < hz * 2; i += 1) {
      const next = stepSpring(
        closeState,
        0,
        dt,
        FLEX_MORPH_SPRING.stiffness,
        FLEX_MORPH_SPRING.damping
      );
      closeState = { value: next.value, velocity: next.velocity };
      if (next.settled) {
        closeSettled = true;
        break;
      }
    }
    assert.equal(closeSettled, true, `close spring must settle within 2s at ${hz}Hz`);
    assert.equal(closeState.value, 0);
    assert.equal(closeState.velocity, 0);
  }

  // Zero/negative dt must never corrupt state
  const unchanged = stepSpring({ value: 0.42, velocity: 1.5 }, 1, 0);
  assert.equal(unchanged.value, 0.42);
  assert.equal(unchanged.velocity, 1.5);
  assert.equal(unchanged.settled, false);
});

test("stepSpring preserves exact position and velocity continuity on mid-flight interruption near p = 0.45", () => {
  const dt = 1 / 120;
  let state: SpringState = { value: 0, velocity: 0 };

  // Advance opening spring until progress reaches ~0.45
  let steps = 0;
  while (state.value < 0.44 && steps < 200) {
    const next = stepSpring(
      state,
      1,
      dt,
      FLEX_MORPH_SPRING.stiffness,
      FLEX_MORPH_SPRING.damping
    );
    state = { value: next.value, velocity: next.velocity };
    steps += 1;
  }

  assert.ok(state.value >= 0.43 && state.value <= 0.52, `expected p ≈ 0.45, got ${state.value}`);
  assert.ok(state.velocity > 0, `expected positive opening velocity, got ${state.velocity}`);

  const interruptPos = state.value;
  const interruptVel = state.velocity;

  // Reverse target mid-flight: 1 -> 0 with exact state handoff (zero snap/jump)
  const firstReverse = stepSpring(
    state,
    0,
    dt,
    FLEX_MORPH_SPRING.stiffness,
    FLEX_MORPH_SPRING.damping
  );

  // Position jump in a single 1/120s step must be bounded strictly by momentum (C1 continuity)
  const posDelta = Math.abs(firstReverse.value - interruptPos);
  assert.ok(
    posDelta <= Math.abs(interruptVel) * dt * 1.15,
    `position jumped discontinuously by ${posDelta}`
  );
  // Velocity must decelerate smoothly (still close to interruptVel after 8.3ms, not flipped instantaneously)
  assert.ok(firstReverse.velocity < interruptVel, "velocity should begin decelerating toward 0");
  assert.ok(
    firstReverse.velocity > 0,
    "positive momentum should smoothly carry through zero before reversing direction"
  );

  // Continue reversing and verify smooth turn-around & convergence to 0
  let cur: SpringState = { value: firstReverse.value, velocity: firstReverse.velocity };
  let turnedAround = false;
  let settledAtZero = false;
  for (let i = 0; i < 300; i += 1) {
    const prevVal = cur.value;
    const next = stepSpring(cur, 0, dt, FLEX_MORPH_SPRING.stiffness, FLEX_MORPH_SPRING.damping);
    if (next.velocity < 0 && next.value < prevVal) {
      turnedAround = true;
    }
    assert.ok(Math.abs(next.value - prevVal) < 0.08, "no single-frame discontinuity during reverse");
    cur = { value: next.value, velocity: next.velocity };
    if (next.settled) {
      settledAtZero = true;
      break;
    }
  }
  assert.equal(turnedAround, true);
  assert.equal(settledAtZero, true);
  assert.equal(cur.value, 0);
  assert.equal(cur.velocity, 0);
});

test("computeFlipMorphTransform matches exact anchor bounds at p = 0 and exact identity at p = 1", () => {
  const anchor: RectLike = { left: 48, top: 120, width: 176, height: 240 };
  const target: RectLike = { left: 180, top: 64, width: 920, height: 740 };
  const anchorRadius = 12;
  const targetRadius = 16;

  // Boundary p = 0: must project targetRect exactly onto anchorRect
  const start = computeFlipMorphTransform(anchor, target, 0, anchorRadius, targetRadius);
  const anchorCx = anchor.left + anchor.width / 2;
  const anchorCy = anchor.top + anchor.height / 2;
  const targetCx = target.left + target.width / 2;
  const targetCy = target.top + target.height / 2;

  assert.ok(Math.abs(start.dx - (anchorCx - targetCx)) < 1e-6);
  assert.ok(Math.abs(start.dy - (anchorCy - targetCy)) < 1e-6);
  assert.ok(Math.abs(target.width * start.scaleX - anchor.width) < 1e-4);
  assert.ok(Math.abs(target.height * start.scaleY - anchor.height) < 1e-4);
  // Scale-compensated border-radius renders true anchorRadius visually
  assert.ok(Math.abs(start.borderRadiusX * start.scaleX - anchorRadius) < 1e-4);
  assert.ok(Math.abs(start.borderRadiusY * start.scaleY - anchorRadius) < 1e-4);
  assert.equal(start.isIdentity, false);
  assert.ok(start.transformCss.startsWith("translate3d("));

  // Midpoint p = 0.5
  const mid = computeFlipMorphTransform(anchor, target, 0.5, anchorRadius, targetRadius);
  assert.ok(Math.abs(mid.dx - (anchorCx - targetCx) * 0.5) < 1e-6);
  assert.ok(Math.abs(mid.dy - (anchorCy - targetCy) * 0.5) < 1e-6);
  assert.ok(mid.scaleX > start.scaleX && mid.scaleX < 1);
  assert.ok(mid.scaleY > start.scaleY && mid.scaleY < 1);
  assert.ok(Math.abs(mid.visualRadiusPx - 14) < 1e-6);
  assert.ok(mid.shellOpacity > 0 && mid.shellOpacity <= 1);
  assert.ok(mid.chromeOpacity > 0 && mid.chromeOpacity < 1);

  // Boundary p = 1: exact identity
  const end = computeFlipMorphTransform(anchor, target, 1, anchorRadius, targetRadius);
  assert.equal(end.dx, 0);
  assert.equal(end.dy, 0);
  assert.equal(end.scaleX, 1);
  assert.equal(end.scaleY, 1);
  assert.equal(end.visualRadiusPx, targetRadius);
  assert.equal(end.borderRadiusX, targetRadius);
  assert.equal(end.borderRadiusY, targetRadius);
  assert.equal(end.shellOpacity, 1);
  assert.equal(end.chromeOpacity, 1);
  assert.equal(end.isIdentity, true);
  assert.equal(end.transformCss, "translate3d(0px, 0px, 0) scale(1, 1)");

  // Graceful null-anchor fallback & safe positive scale floor on negative overshoot
  const fallback = computeFlipMorphTransform(null, target, -0.2);
  assert.ok(fallback.scaleX >= 0.05 && fallback.scaleY >= 0.05);
  assert.equal(fallback.shellOpacity, 0);
});

test("computeUnderlyingDetailsState smoothly scales details 1.0 -> 0.95 and dims scrim 0 -> 0.48", () => {
  const rest = computeUnderlyingDetailsState(0);
  assert.equal(rest.scale, 1);
  assert.equal(rest.scrimOpacity, 0);
  assert.equal(rest.borderRadiusPx, 0);
  assert.equal(rest.active, false);
  assert.equal(rest.transformCss, "");

  const mid = computeUnderlyingDetailsState(0.5);
  assert.ok(Math.abs(mid.scale - 0.975) < 1e-6);
  assert.ok(Math.abs(mid.scrimOpacity - 0.24) < 1e-6);
  assert.equal(mid.active, true);
  assert.ok(mid.transformCss.includes("scale("));

  const open = computeUnderlyingDetailsState(1);
  assert.equal(open.scale, FLEX_UNDERLYING_MIN_SCALE);
  assert.equal(open.scrimOpacity, FLEX_UNDERLYING_MAX_SCRIM_OPACITY);
  assert.equal(open.borderRadiusPx, 16);
  assert.equal(open.active, true);
  assert.equal(open.transformCss, "scale(0.95000)");

  // Out-of-range spring overshoot clamps cleanly
  assert.equal(computeUnderlyingDetailsState(-0.08).scale, 1);
  assert.equal(computeUnderlyingDetailsState(-0.08).scrimOpacity, 0);
  assert.equal(computeUnderlyingDetailsState(1.12).scale, FLEX_UNDERLYING_MIN_SCALE);
  assert.equal(computeUnderlyingDetailsState(1.12).scrimOpacity, FLEX_UNDERLYING_MAX_SCRIM_OPACITY);
});

test("computePointerTiltTarget and stepGyroTilt normalize, calibrate baseline, damp, and clamp to +-10 deg", () => {
  const cardRect: RectLike = { left: 100, top: 200, width: 300, height: 375 };

  // Center of card -> exact 0 deg
  const center = computePointerTiltTarget(250, 387.5, cardRect);
  assert.equal(center.rotateX, 0);
  assert.equal(center.rotateY, 0);
  assert.equal(center.normX, 0);
  assert.equal(center.normY, 0);

  // Top-right corner -> +10 deg rotateX, +10 deg rotateY
  const topRight = computePointerTiltTarget(400, 200, cardRect);
  assert.equal(topRight.rotateX, FLEX_TILT_MAX_DEG);
  assert.equal(topRight.rotateY, FLEX_TILT_MAX_DEG);

  // Far outside bottom-left -> strictly clamped to -10 deg
  const farBottomLeft = computePointerTiltTarget(-500, 2000, cardRect);
  assert.equal(farBottomLeft.rotateX, -FLEX_TILT_MAX_DEG);
  assert.equal(farBottomLeft.rotateY, -FLEX_TILT_MAX_DEG);
  assert.equal(farBottomLeft.normX, -1);
  assert.equal(farBottomLeft.normY, 1);

  // Null rect -> neutral 0
  assert.deepEqual(computePointerTiltTarget(200, 200, null), {
    rotateX: 0,
    rotateY: 0,
    normX: 0,
    normY: 0,
  });

  // Gyroscope: ignores null samples without calibrating
  let gyro = createGyroTiltState();
  gyro = stepGyroTilt(gyro, { beta: null, gamma: null }, 1 / 60);
  assert.equal(gyro.calibrated, false);
  assert.equal(gyro.rotateX, 0);
  assert.equal(gyro.rotateY, 0);

  // First valid sample at held posture (beta=48, gamma=-4) calibrates neutral baseline at 0 deg
  gyro = stepGyroTilt(gyro, { beta: 48, gamma: -4 }, 1 / 60);
  assert.equal(gyro.calibrated, true);
  assert.equal(gyro.baselineBeta, 48);
  assert.equal(gyro.baselineGamma, -4);
  assert.equal(gyro.rotateX, 0);
  assert.equal(gyro.rotateY, 0);

  // Extreme tilt (+80 deg roll, -70 deg pitch) damps smoothly and strictly clamps to +-10 deg
  for (let i = 0; i < 40; i += 1) {
    gyro = stepGyroTilt(gyro, { beta: -22, gamma: 76 }, 1 / 60);
    assert.ok(Math.abs(gyro.rotateX) <= FLEX_TILT_MAX_DEG + 1e-9);
    assert.ok(Math.abs(gyro.rotateY) <= FLEX_TILT_MAX_DEG + 1e-9);
  }
  assert.ok(gyro.rotateY > 7 && gyro.rotateY <= FLEX_TILT_MAX_DEG);
  assert.ok(gyro.rotateX > 7 && gyro.rotateX <= FLEX_TILT_MAX_DEG);

  // Transform formatter clears at rest and includes perspective + rotations when tilted
  assert.equal(formatCardTiltTransformCss(0, 0), "");
  assert.ok(formatCardTiltTransformCss(4.5, -6.2).includes("perspective(960px)"));
  assert.ok(formatCardTiltTransformCss(4.5, -6.2).includes("rotateX(4.500deg)"));
  assert.ok(formatCardTiltTransformCss(4.5, -6.2).includes("rotateY(-6.200deg)"));
});

test("computeSpecularGlare sweeps GPU translate3d coordinates opposite tilt with bounded opacity", () => {
  const flat = computeSpecularGlare(0, 0);
  assert.equal(flat.translateXPct, 0);
  assert.equal(flat.translateYPct, 0);
  assert.equal(flat.lightXNorm, 0.5);
  assert.equal(flat.lightYNorm, 0.5);
  assert.equal(flat.opacity, 0);

  // Tilting right (+rotateY) and up (+rotateX -> ny < 0) moves highlight left and down smoothly
  const tilted = computeSpecularGlare(6, 8, FLEX_TILT_MAX_DEG, false);
  assert.ok(tilted.translateXPct < 0, "positive rotateY should shift specular highlight left");
  assert.ok(tilted.translateYPct > 0, "positive rotateX should shift specular highlight down");
  assert.ok(tilted.lightXNorm < 0.5 && tilted.lightXNorm >= 0.05);
  assert.ok(tilted.lightYNorm > 0.5 && tilted.lightYNorm <= 0.95);
  assert.ok(tilted.opacity > 0 && tilted.opacity <= 0.44);
  assert.ok(tilted.transformCss.startsWith("translate3d("));

  // Light background uses a softer glare cap
  const lightBg = computeSpecularGlare(10, 10, FLEX_TILT_MAX_DEG, true);
  assert.ok(lightBg.opacity <= 0.34);
});

test("computeChromaticAberration yields zero shift at rest and symmetric bounded red/cyan fringe when tilted", () => {
  const flat = computeChromaticAberration(0, 0);
  assert.equal(flat.redOffsetX, 0);
  assert.equal(flat.redOffsetY, 0);
  assert.equal(flat.cyanOffsetX, 0);
  assert.equal(flat.cyanOffsetY, 0);
  assert.equal(flat.edgeOpacity, 0);
  assert.equal(flat.titleRedOffsetX, 0);
  assert.equal(flat.titleCyanOffsetX, 0);
  assert.equal(flat.titleOpacity, 0);

  const mild = computeChromaticAberration(3, 4);
  const strong = computeChromaticAberration(8, 9);

  // Strictly symmetric red/cyan dispersion
  assert.equal(mild.cyanOffsetX, -mild.redOffsetX);
  assert.equal(mild.cyanOffsetY, -mild.redOffsetY);
  assert.equal(mild.titleCyanOffsetX, -mild.titleRedOffsetX);
  assert.equal(mild.titleCyanOffsetY, -mild.titleRedOffsetY);

  // Scales monotonically with tilt magnitude while staying subtle & legible
  assert.ok(strong.strength > mild.strength);
  assert.ok(strong.edgeOpacity > mild.edgeOpacity);
  assert.ok(strong.titleOpacity > mild.titleOpacity);
  assert.ok(Math.hypot(strong.redOffsetX, strong.redOffsetY) <= 2.6 + 1e-6);
  assert.ok(Math.hypot(strong.titleRedOffsetX, strong.titleRedOffsetY) <= 1.5 + 1e-6);
  assert.ok(strong.edgeOpacity <= 0.42);
  assert.ok(strong.titleOpacity <= 0.34);
  assert.ok(strong.edgeRedTransformCss.startsWith("translate3d("));
  assert.ok(strong.edgeCyanTransformCss.startsWith("translate3d("));
  assert.ok(strong.titleRedTransformCss.startsWith("translate3d("));
  assert.ok(strong.titleCyanTransformCss.startsWith("translate3d("));
});

test("computeSlideUpTransform slides upward from travelPx at p=0 to exact 0px identity at p=1", () => {
  const start = computeSlideUpTransform(0, 600);
  assert.equal(start.translateY, 600);
  assert.equal(start.shellOpacity, 0);
  assert.equal(start.isIdentity, false);
  assert.equal(start.transformCss, "translate3d(0px, 600.00px, 0)");

  const mid = computeSlideUpTransform(0.5, 600);
  assert.equal(mid.translateY, 300);
  assert.ok(mid.shellOpacity > 0 && mid.shellOpacity <= 1);
  assert.ok(mid.chromeOpacity > 0 && mid.chromeOpacity < 1);

  const end = computeSlideUpTransform(1, 600);
  assert.equal(end.translateY, 0);
  assert.equal(end.shellOpacity, 1);
  assert.equal(end.chromeOpacity, 1);
  assert.equal(end.isIdentity, true);
  assert.equal(end.transformCss, "translate3d(0px, 0px, 0)");
});

test("polynomialSmin and computeDynamicMetaballK taper cleanly to 0 at snap detachment (3.5px)", () => {
  assert.equal(polynomialSmin(4, 10, 0), 4);
  assert.ok(polynomialSmin(2, 2, 24) < 2, "smin should smooth-blend equal distances");

  const openStart = computeDynamicMetaballK(-6, "open");
  const openSnap = computeDynamicMetaballK(3.5, "open");
  assert.ok(openStart > 20);
  assert.equal(openSnap, 0, "k must reach 0 at 3.5px to prevent taffy artifact");

  const closeFar = computeDynamicMetaballK(5, "close");
  const closeFused = computeDynamicMetaballK(-18, "close");
  assert.equal(closeFar, 0);
  assert.ok(closeFused >= 30 && closeFused <= 34);
});

test("buildSquircleClipPathCss generates continuous n=4 superellipse polygon", () => {
  const poly = buildSquircleClipPathCss(360, 270, 58, 4, 8);
  assert.ok(poly.startsWith("polygon(") && poly.endsWith(")"));
  assert.ok(poly.split(",").length >= 32);
});

test("computeCoupledCardTilt produces identical CCW tilt sign on open and close", () => {
  const openTilt = computeCoupledCardTilt(0.7, 0.15, "open");
  const closeTilt = computeCoupledCardTilt(0.7, 0.15, "close");
  assert.ok(openTilt.deltaP > 0 && closeTilt.deltaP > 0);
  assert.ok(openTilt.rotateYDeg > 0 && closeTilt.rotateYDeg > 0);
  assert.ok(openTilt.rotateZDeg < 0 && closeTilt.rotateZDeg < 0, "both open & close tilt CCW");
  assert.equal(computeCoupledCardTilt(0.2, 0.5, "open").deltaP, 0);
});

test("stepDynamicIsland runs atomic handoff, 33ms close cutoff, and C1 mid-flight reversal", () => {
  const anchor: RectLike = { left: 10, top: 200, width: 46, height: 180 };
  const target: RectLike = { left: 64, top: 140, width: 320, height: 240 };
  const viewport = { width: 412, height: 820 };

  let state = createDynamicIslandState(false);
  let sawMetaball = false;
  let sawAtomicHandoff = false;

  for (let i = 0; i < 60; i += 1) {
    const res = stepDynamicIsland(state, true, 1 / 60, anchor, target, viewport);
    state = res.state;
    if (res.pass1.showProxyCard) {
      sawMetaball = true;
      assert.equal(res.pass2.visible, false, "Pass 2 must stay hidden while Pass 1 proxy is active");
    }
    if (res.pass2.visible && res.pass2.glassReveal <= 0.2) {
      sawAtomicHandoff = true;
      assert.ok(res.pass2.blackVeilOpacity >= 0.8);
      assert.equal(res.pass1.showProxyCard, false);
    }
    if (state.settled) break;
  }

  assert.equal(sawMetaball, true);
  assert.equal(sawAtomicHandoff, true);
  assert.equal(state.settled, true);

  // Close cycle: fast 33ms cutoff before metaball refusion
  let sawCutoffZeroBeforeRefusion = false;
  for (let i = 0; i < 60; i += 1) {
    const res = stepDynamicIsland(state, false, 1 / 60, anchor, target, viewport);
    state = res.state;
    if (res.pass3.headerOpacity === 0 && !res.pass1.showProxyCard) {
      sawCutoffZeroBeforeRefusion = true;
    }
    if (state.settled) break;
  }
  assert.equal(sawCutoffZeroBeforeRefusion, true);
  assert.equal(state.settled, true);
});

test("evaluateCoverDragGesture disambiguates tap <=8px vs drag >8px and detects midline swap", () => {
  const cardRect: RectLike = { left: 40, top: 100, width: 320, height: 240 };
  const tap = evaluateCoverDragGesture({
    startX: 100,
    startY: 180,
    currentX: 104,
    currentY: 183,
    cardRect,
    direction: "row",
    currentPlacement: "start",
    initialPanX: 0,
    initialPanY: 0,
  });
  assert.equal(tap.exceededThreshold, false);
  assert.equal(tap.swapTargetPlacement, null);

  const swap = evaluateCoverDragGesture({
    startX: 100,
    startY: 180,
    currentX: 280,
    currentY: 185,
    cardRect,
    direction: "row",
    currentPlacement: "start",
    initialPanX: 0,
    initialPanY: 0,
  });
  assert.equal(swap.exceededThreshold, true);
  assert.equal(swap.swapTargetPlacement, "end");
});

test("createSettledDynamicIslandFrame returns settled non-blank snapshot for reducedMotion", () => {
  const anchor: RectLike = { left: 16, top: 80, width: 120, height: 170 };
  const target: RectLike = { left: 46, top: 266, width: 320, height: 240 };
  const vp = { width: 412, height: 820 };

  const frame = createSettledDynamicIslandFrame(true, anchor, target, vp);
  assert.equal(frame.state.settled, true);
  assert.equal(frame.state.handoffMode, "glass");
  assert.equal(frame.pass1.active, false);
  assert.equal(frame.pass2.visible, true);
  assert.equal(frame.pass2.glassReveal, 1);
  assert.equal(frame.pass2.blackVeilOpacity, 0);
  assert.equal(frame.pass3.coverOpacity, 1);
  assert.equal(frame.pass3.headerOpacity, 1);
  assert.equal(frame.pass3.lowerOpacity, 1);
  assert.equal(frame.pass3.saveBarOpacity, 1);
  assert.equal(frame.pass3.headerBlurPx, 0);
  assert.equal(frame.pass3.lowerBlurPx, 0);

  const next = stepDynamicIsland(frame.state, true, 1 / 60, anchor, target, vp);
  assert.equal(next.state.settled, true);
  assert.equal(next.pass3.headerOpacity, 1);
});

test("portrait 412x820 Share-button open tapers sminK to 0, flips 180->0 deg, and slides Save out last", () => {
  const anchor: RectLike = { left: 146, top: 625, width: 118, height: 44 };
  const target: RectLike = { left: 46, top: 245, width: 320, height: 240 };
  const vp = { width: 412, height: 820 };

  let state = createDynamicIslandState(false);
  let openMs = 0;
  let minKBeforeHandoff = Infinity;
  let handoffGlass: number | null = null;
  let handoffVeil: number | null = null;
  let handoffFlipDeg: number | null = null;
  let sawSaveTuckedDuringFlip = false;

  for (let i = 1; i <= 80; i += 1) {
    const res = stepDynamicIsland(state, true, 1 / 60, anchor, target, vp);
    openMs = i * (1000 / 60);
    if (handoffGlass === null && res.pass1.sminKPx < minKBeforeHandoff) {
      minKBeforeHandoff = res.pass1.sminKPx;
    }
    if (handoffGlass === null && res.pass2.visible) {
      handoffGlass = res.pass2.glassReveal;
      handoffVeil = res.pass2.blackVeilOpacity;
      handoffFlipDeg = res.pass2.flipDeg;
      minKBeforeHandoff = Math.min(minKBeforeHandoff, res.pass1.sminKPx);
    }
    if (res.pass2.flipDeg > 45 && res.pass3.saveSlideProgress === 0 && res.pass3.saveBarTranslateYPx < 0) {
      sawSaveTuckedDuringFlip = true;
    }
    state = res.state;
    if (state.settled) break;
  }

  assert.ok(minKBeforeHandoff <= 12, `sminK must taper toward 0 before handoff, got ${minKBeforeHandoff}`);
  assert.equal(handoffGlass, 0, "open handoff frame must emit exact glassReveal = 0.0");
  assert.equal(handoffVeil, 1, "open handoff frame must emit exact blackVeilOpacity = 1.0");
  assert.equal(handoffFlipDeg, 180, "open handoff must start on back face (180 deg)");
  assert.equal(sawSaveTuckedDuringFlip, true, "Save Image must stay tucked behind card during flip");
  assert.equal(state.settled, true, `open must settle within 80 frames, got ${openMs.toFixed(1)}ms`);

  // Close: Save Image retracts behind card FIRST, then card flips 0->180 and fuses into Share button
  let closeMs = 0;
  let sawSaveRetractBeforeFlip = false;
  let sawBackFaceOnClose = false;
  for (let i = 1; i <= 80; i += 1) {
    const res = stepDynamicIsland(state, false, 1 / 60, anchor, target, vp);
    closeMs = i * (1000 / 60);
    if (res.state.closeStage === "retract-save" && res.pass2.flipDeg === 0 && res.pass3.saveSlideProgress < 1) {
      sawSaveRetractBeforeFlip = true;
    }
    if (res.pass2.showingBackFace) {
      sawBackFaceOnClose = true;
    }
    state = res.state;
    if (state.settled) break;
  }
  assert.equal(sawSaveRetractBeforeFlip, true, "Save Image must retract before card flips/retracts");
  assert.equal(sawBackFaceOnClose, true, "Card must flip back toward 180 deg on close");
  assert.equal(state.settled, true, `close must settle within 80 frames, got ${closeMs.toFixed(1)}ms`);
});

test("rapid mid-flight open->close and close->open reversals never flash controls or black veil", () => {
  const anchor: RectLike = { left: 10, top: 200, width: 46, height: 180 };
  const target: RectLike = { left: 64, top: 140, width: 320, height: 240 };
  const vp = { width: 412, height: 820 };

  // Open 80ms (still metaball), reverse to close -> zero UI flash
  let s1 = createDynamicIslandState(false);
  for (let i = 0; i < 5; i += 1) {
    s1 = stepDynamicIsland(s1, true, 1 / 60, anchor, target, vp).state;
  }
  const revClose = stepDynamicIsland(s1, false, 1 / 60, anchor, target, vp);
  assert.equal(revClose.pass3.saveBarOpacity, 0);
  assert.equal(revClose.pass2.glassReveal, 0);

  // Open to settled, close 50ms (still glass), reverse back to open -> no black flash
  let s2 = createSettledDynamicIslandFrame(true, anchor, target, vp).state;
  for (let i = 0; i < 3; i += 1) {
    s2 = stepDynamicIsland(s2, false, 1 / 60, anchor, target, vp).state;
  }
  const revOpen = stepDynamicIsland(s2, true, 1 / 60, anchor, target, vp);
  assert.ok(revOpen.pass2.glassReveal > 0.8, `expected glassReveal > 0.8, got ${revOpen.pass2.glassReveal}`);
  assert.ok(revOpen.pass3.headerOpacity > 0.8, `expected headerOpacity > 0.8, got ${revOpen.pass3.headerOpacity}`);
});

test("computeFlipOpacity and showcase open/close fade 0 -> 0.5 (back face) -> 1.0 within ~750ms/~600ms", () => {
  assert.equal(computeFlipOpacity(180), 0.5);
  assert.equal(computeFlipOpacity(90), 0.5);
  assert.equal(computeFlipOpacity(0), 1.0);
  const mid = computeFlipOpacity(45);
  assert.ok(mid > 0.5 && mid < 1.0);

  const anchor: RectLike = { left: 146, top: 625, width: 118, height: 44 };
  const target: RectLike = { left: 46, top: 245, width: 320, height: 240 };
  const vp = { width: 412, height: 820 };

  let state = createDynamicIslandState(false);
  const firstOpen = stepDynamicIsland(state, true, 1 / 60, anchor, target, vp);
  assert.ok(firstOpen.pass1.silhouetteOpacity < 0.05, "should start near 0 opacity at Share button");
  assert.equal(easeBalanced(0), 0);
  assert.ok(Math.abs(easeBalanced(0.5) - 0.5) < 1e-12);
  assert.equal(easeBalanced(1), 1);
  state = firstOpen.state;

  let openMs = 1000 / 60;
  let handoffOpacity: number | null = null;
  let prevTop = firstOpen.pass2.cardRect.top;
  const openYDeltas: number[] = [];
  for (let i = 2; i <= 90; i += 1) {
    const res = stepDynamicIsland(state, true, 1 / 60, anchor, target, vp);
    openMs = i * (1000 / 60);
    if (openMs <= 540) {
      openYDeltas.push(Math.abs(res.pass2.cardRect.top - prevTop));
    }
    prevTop = res.pass2.cardRect.top;
    if (handoffOpacity === null && res.pass2.visible) {
      handoffOpacity = res.pass2.opacity;
    }
    state = res.state;
    if (state.settled) break;
  }
  const avgYDelta = openYDeltas.reduce((a, b) => a + b, 0) / openYDeltas.length;
  const maxYDelta = Math.max(...openYDeltas);
  assert.ok(maxYDelta / avgYDelta <= 2.0, `open Y velocity ratio ${(maxYDelta / avgYDelta).toFixed(2)}x exceeds 2.0x`);
  assert.equal(handoffOpacity, 0.5, "back-face handoff must be exact 0.50 opacity");
  assert.equal(state.settled, true);
  assert.ok(openMs >= 700 && openMs <= 800, `open settle ${openMs.toFixed(1)}ms outside 700..800ms`);

  let closeMs = 0;
  let lastSilhouetteOpacity = 1;
  for (let i = 1; i <= 90; i += 1) {
    const res = stepDynamicIsland(state, false, 1 / 60, anchor, target, vp);
    closeMs = i * (1000 / 60);
    if (res.pass1.showProxyCard) {
      lastSilhouetteOpacity = res.pass1.silhouetteOpacity;
    }
    state = res.state;
    if (state.settled) break;
  }
  assert.equal(state.settled, true);
  assert.ok(lastSilhouetteOpacity <= 0.05, `close silhouette must fade toward 0 at Share button, got ${lastSilhouetteOpacity}`);
  assert.ok(closeMs >= 560 && closeMs <= 640, `close settle ${closeMs.toFixed(1)}ms outside 560..640ms`);
});

test("stepDynamicIsland maintains monotonic backdropOpacity, smooth handoff flipDeg, and zero per-frame Pass 3 blur", () => {
  const anchor: RectLike = { left: 146, top: 625, width: 118, height: 44 };
  const target: RectLike = { left: 46, top: 245, width: 320, height: 240 };
  const vp = { width: 412, height: 820 };

  let state = createDynamicIslandState(false);
  let prevBackdrop = 0;
  let handoffSeen = false;
  let prevFlipDeg = 180;

  for (let i = 1; i <= 80; i += 1) {
    const res = stepDynamicIsland(state, true, 1 / 60, anchor, target, vp);
    assert.ok(
      res.backdropOpacity >= prevBackdrop - 1e-6,
      `open backdropOpacity regressed from ${prevBackdrop} to ${res.backdropOpacity}`
    );
    assert.ok(
      res.backdropOpacity - prevBackdrop <= 0.08,
      `open backdropOpacity jumped by ${res.backdropOpacity - prevBackdrop}`
    );
    prevBackdrop = res.backdropOpacity;

    assert.equal(res.pass3.headerBlurPx, 0, "open headerBlurPx must be 0");
    assert.equal(res.pass3.lowerBlurPx, 0, "open lowerBlurPx must be 0");

    if (res.pass2.visible) {
      if (!handoffSeen) {
        handoffSeen = true;
        assert.equal(res.pass2.flipDeg, 180);
      } else {
        assert.ok(
          Math.abs(prevFlipDeg - res.pass2.flipDeg) <= 15,
          `open flipDeg snapped from ${prevFlipDeg} to ${res.pass2.flipDeg}`
        );
      }
      prevFlipDeg = res.pass2.flipDeg;
    }

    state = res.state;
    if (state.settled) break;
  }
  assert.equal(handoffSeen, true);

  prevBackdrop = 1;
  for (let i = 1; i <= 80; i += 1) {
    const res = stepDynamicIsland(state, false, 1 / 60, anchor, target, vp);
    assert.ok(
      res.backdropOpacity <= prevBackdrop + 1e-6,
      `close backdropOpacity increased from ${prevBackdrop} to ${res.backdropOpacity}`
    );
    assert.ok(
      prevBackdrop - res.backdropOpacity <= 0.08,
      `close backdropOpacity dropped by ${prevBackdrop - res.backdropOpacity}`
    );
    prevBackdrop = res.backdropOpacity;

    assert.equal(res.pass3.headerBlurPx, 0, "close headerBlurPx must be 0");
    assert.equal(res.pass3.lowerBlurPx, 0, "close lowerBlurPx must be 0");

    state = res.state;
    if (state.settled) break;
  }
});
