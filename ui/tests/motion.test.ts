import assert from "node:assert/strict";
import test from "node:test";
import {
  animatePageSlide,
  backdropFade,
  badgePop,
  collapseReveal,
  easeSnappy,
  easeSpringClose,
  easeSpringOpen,
  easeSpringOpenH,
  easeSpringOpenW,
  flipDuration,
  getMorphSpringParams,
  glassMenu,
  glassSheet,
  glassSheetOut,
  itemExit,
  modalDismiss,
  modalScale,
  MOTION_DURATION,
  prefersReducedMotion,
  quickCollapseReveal,
  setReducedMotion,
  shouldStaggerItem,
  Spring,
  SPRING_PHYSICS,
  staggerDelay,
} from "../src/lib/motion.ts";

test("locked 240Hz spring physics defaults match Bounce 0.62, Stiffness 340, Elasticity 14%, 1x", () => {
  assert.equal(SPRING_PHYSICS.bounce, 0.62);
  assert.equal(SPRING_PHYSICS.stiffness, 340);
  assert.equal(SPRING_PHYSICS.elasticity, 14);
  assert.equal(SPRING_PHYSICS.speed, 1);
  assert.equal(SPRING_PHYSICS.fixedDt, 1 / 240);

  const open = getMorphSpringParams(true);
  assert.ok(open.kH > SPRING_PHYSICS.stiffness);
  assert.ok(open.kW < SPRING_PHYSICS.stiffness);
  assert.equal(open.zMain, 0.62);

  const close = getMorphSpringParams(false);
  assert.ok(close.zMain > open.zMain);
  assert.ok(close.kH > SPRING_PHYSICS.stiffness);
});

test("240Hz Spring overshoots cleanly at Bounce 0.62 / Stiffness 340 and settles to target", () => {
  const sp = new Spring(0);
  sp.target = 1;
  let peak = 0;
  for (let i = 0; i < 240; i += 1) {
    sp.step(SPRING_PHYSICS.fixedDt, SPRING_PHYSICS.stiffness, SPRING_PHYSICS.bounce);
    if (sp.x > peak) peak = sp.x;
  }
  assert.ok(peak > 1.05 && peak < 1.12, `Expected natural ~8.3% overshoot, got ${peak}`);
  assert.ok(sp.isSettled(0.001, 0.005));
});

test("spring curves hit exact endpoints with natural underdamped overshoot and 14% H/W phase offset", () => {
  assert.equal(easeSpringOpen(0), 0);
  assert.equal(easeSpringOpen(1), 1);
  assert.equal(easeSpringClose(0), 0);
  assert.equal(easeSpringClose(1), 1);

  let maxOpen = 0;
  for (let i = 1; i < 100; i += 1) {
    const v = easeSpringOpen(i / 100);
    if (v > maxOpen) maxOpen = v;
  }
  assert.ok(maxOpen > 1.05 && maxOpen < 1.12);

  assert.ok(easeSpringOpenH(0.22) > easeSpringOpenW(0.22));
});

test("setReducedMotion toggles prefersReducedMotion and disables stagger/FLIP durations", () => {
  const dummyEl = {} as Element;
  setReducedMotion(true);
  assert.equal(prefersReducedMotion(), true);
  assert.equal(flipDuration(180, 10), 0);
  assert.equal(shouldStaggerItem(0, 10), false);
  assert.equal(staggerDelay(2, 18, 180, 10), 0);
  assert.equal(backdropFade(dummyEl).duration, 0);
  assert.equal(modalScale(dummyEl).duration, 0);
  assert.equal(modalDismiss(dummyEl).duration, 0);
  assert.equal(glassMenu(dummyEl).duration, 0);
  assert.equal(glassSheet(dummyEl).duration, 0);
  assert.equal(glassSheetOut(dummyEl).duration, 0);
  assert.equal(badgePop(dummyEl).duration, 0);
  assert.equal(collapseReveal(dummyEl).duration, 0);
  assert.equal(quickCollapseReveal(dummyEl).duration, 0);
  assert.equal(itemExit(dummyEl).duration, 0);
  assert.equal(animatePageSlide(dummyEl as HTMLElement, "translate3d(0,0,0)", "translate3d(100%,0,0)"), null);
  setReducedMotion(false);
  assert.equal(prefersReducedMotion(), false);
});

test("easeSnappy accurately solves cubic-bezier(0.2, 0, 0, 1) with exact endpoints", () => {
  assert.equal(easeSnappy(0), 0);
  assert.equal(easeSnappy(1), 1);
  assert.ok(easeSnappy(0.5) > 0.7);
  let prev = 0;
  for (let i = 1; i <= 20; i += 1) {
    const v = easeSnappy(i / 20);
    assert.ok(v >= prev);
    prev = v;
  }
});

test("long-list stagger guard caps item count and skips stagger on long lists", () => {
  assert.equal(shouldStaggerItem(0, 10), true);
  assert.equal(shouldStaggerItem(MOTION_DURATION.staggerMaxItems - 1, 20), true);
  assert.equal(shouldStaggerItem(MOTION_DURATION.staggerMaxItems, 20), false);
  assert.equal(shouldStaggerItem(0, MOTION_DURATION.longListSkipThreshold + 1), false);
  assert.equal(staggerDelay(4, 18, 180, 100), 0);
  assert.equal(staggerDelay(4, 18, 180, 12), 72);
  assert.equal(staggerDelay(11, 30, 180, 12), MOTION_DURATION.staggerMaxTotal);
});

test("flipDuration respects upper cap and skips FLIP on very long lists", () => {
  assert.equal(flipDuration(180, 20), 180);
  assert.equal(flipDuration(500, 20), MOTION_DURATION.flipMax);
  assert.equal(flipDuration(180, MOTION_DURATION.flipSkipThreshold + 10), 0);
});

test("GPU transition helpers produce bounded spring durations and compositor-only CSS", () => {
  const dummyEl = {} as Element;

  const badge = badgePop(dummyEl, { duration: 400, start: 0.7 });
  assert.equal(badge.duration, 400);
  const badgeMid = badge.css?.(0.5, 0.5) ?? "";
  assert.match(badgeMid, /opacity:\s*0\.5/);
  assert.match(badgeMid, /transform:\s*scale\(/);

  const panel = collapseReveal(dummyEl, { duration: 50, y: 8 });
  assert.equal(panel.duration, 320);
  const panelStart = panel.css?.(0, 1) ?? "";
  assert.match(panelStart, /translate3d\(0,\s*-8\.00px,\s*0\)/);
  assert.ok(!panelStart.includes("height:"));

  const menu = glassMenu(dummyEl, { origin: "bottom right" });
  assert.equal(menu.duration, 420);
  const menuMid = menu.css?.(0.25, 0.75) ?? "";
  assert.match(menuMid, /scale3d\(/);
  assert.ok(!menuMid.includes("width:"));

  const fastMenu = glassMenu(dummyEl, { origin: "top right", duration: 170 });
  assert.equal(fastMenu.duration, 170);
  assert.equal(glassMenu(dummyEl, { duration: 40 }).duration, 140);

  const fastPanel = quickCollapseReveal(dummyEl);
  assert.equal(fastPanel.duration, 140);
  assert.equal(quickCollapseReveal(dummyEl, { duration: 40 }).duration, 100);
  assert.equal(quickCollapseReveal(dummyEl, { duration: 500 }).duration, 260);
  const fastPanelStart = fastPanel.css?.(0, 1) ?? "";
  assert.match(fastPanelStart, /translate3d\(0,\s*-6\.00px,\s*0\)/);
  assert.ok(!fastPanelStart.includes("height:"));

  const exit = itemExit(dummyEl, { duration: 300 });
  assert.equal(exit.duration, 300);
  const exitMid = exit.css?.(0.5, 0.5) ?? "";
  assert.match(exitMid, /opacity:\s*0\.5/);
  assert.match(exitMid, /transform:\s*translate3d\(/);
});
