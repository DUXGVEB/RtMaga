import assert from "node:assert/strict";
import test from "node:test";
import {
  FLEX_MORPH_SPRING,
  FLEX_TILT_MAX_DEG,
  FLEX_UNDERLYING_MAX_SCRIM_OPACITY,
  FLEX_UNDERLYING_MIN_SCALE,
  computeChromaticAberration,
  computeFlipMorphTransform,
  computePointerTiltTarget,
  computeRadiantOrbTransforms,
  computeSpecularGlare,
  computeUnderlyingDetailsState,
  createGyroTiltState,
  formatCardTiltTransformCss,
  shouldAnimateRadiantPreview,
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

test("live Radiant gradient motion gates properly and closes seamlessly over 2*PI", () => {
  assert.equal(
    shouldAnimateRadiantPreview({
      bgMode: "radiant",
      isOpen: true,
      isExporting: false,
      reducedMotion: false,
      pageVisible: true,
    }),
    true
  );

  // Must automatically pause in Solid mode, on close, during export, hidden tab, or reduced motion
  assert.equal(
    shouldAnimateRadiantPreview({
      bgMode: "solid",
      isOpen: true,
      isExporting: false,
      reducedMotion: false,
    }),
    false
  );
  assert.equal(
    shouldAnimateRadiantPreview({
      bgMode: "radiant",
      isOpen: false,
      isExporting: false,
      reducedMotion: false,
    }),
    false
  );
  assert.equal(
    shouldAnimateRadiantPreview({
      bgMode: "radiant",
      isOpen: true,
      isExporting: true,
      reducedMotion: false,
    }),
    false
  );
  assert.equal(
    shouldAnimateRadiantPreview({
      bgMode: "radiant",
      isOpen: true,
      isExporting: false,
      reducedMotion: true,
    }),
    false
  );
  assert.equal(
    shouldAnimateRadiantPreview({
      bgMode: "radiant",
      isOpen: true,
      isExporting: false,
      reducedMotion: false,
      pageVisible: false,
    }),
    false
  );

  // Seamless periodic loop closure
  const start = computeRadiantOrbTransforms(0);
  const fullCycle = computeRadiantOrbTransforms(Math.PI * 2);
  assert.ok(Math.abs(start.orbAXPct - fullCycle.orbAXPct) < 1e-9);
  assert.ok(Math.abs(start.orbAYPct - fullCycle.orbAYPct) < 1e-9);
  assert.ok(Math.abs(start.orbBXPct - fullCycle.orbBXPct) < 1e-9);
  assert.ok(Math.abs(start.orbBYPct - fullCycle.orbBYPct) < 1e-9);
  assert.ok(start.orbATransform.includes("translate3d("));
  assert.ok(start.sheenTransform.includes("rotate("));
});
