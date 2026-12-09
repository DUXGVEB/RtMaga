import assert from "node:assert/strict";
import test from "node:test";
import {
  computeFloatingBounds,
  mapToOneHandedThumbPercent,
  resolveFloatingPositions,
} from "../src/lib/floatingLayout.ts";
import {
  clampZoomPan,
  computeAnchoredZoom,
  computePageLoadMode,
  computeVerticalSpeedMultiplier,
  detectWebtoonFromDimensions,
} from "../src/lib/readerLayout.ts";

test("computePageLoadMode honors the configured 5..8 image preload window", () => {
  assert.equal(computePageLoadMode(6, 0, 6, true), "preload");
  assert.equal(computePageLoadMode(8, 0, 8, true), "preload");
  assert.equal(computePageLoadMode(9, 0, 8, true), "idle");
  assert.equal(computePageLoadMode(14, 0, 8, true), "unload");
  assert.equal(computePageLoadMode(5, 0, 2, true), "preload", "window is clamped to the supported minimum");
});

test("computeAnchoredZoom keeps exact clicked pixel anchored under pointer", () => {
  const vpW = 1000;
  const vpH = 800;
  const content = { left: 100, top: 0, width: 800, height: 800 };
  const px = 650;
  const py = 250;

  const res = computeAnchoredZoom(px, py, { scale: 1, tx: 0, ty: 0 }, 2, vpW, vpH, content);
  assert.equal(res.scale, 2);

  // Under transform-origin: 0 0, unscaled point (px, py) maps to (px * scale + tx, py * scale + ty).
  // When unclamped, it must remain pinned directly under (px, py)!
  const mappedX = px * res.scale + res.tx;
  const mappedY = py * res.scale + res.ty;
  assert.ok(Math.abs(mappedX - px) < 0.05, `expected mappedX=${mappedX} to equal px=${px}`);
  assert.ok(Math.abs(mappedY - py) < 0.05, `expected mappedY=${mappedY} to equal py=${py}`);
});

test("computeAnchoredZoom clamps edges so scaled image never leaves empty viewport gap", () => {
  const vpW = 1000;
  const vpH = 800;
  const content = { left: 0, top: 0, width: 1000, height: 800 };

  // Clicking near top-left corner (10, 10) at 2x zoom would want tx=-10, ty=-10, valid inside [ -1000..0 ].
  const corner = computeAnchoredZoom(10, 10, { scale: 1, tx: 0, ty: 0 }, 2, vpW, vpH, content);
  assert.ok(corner.tx <= 0 && corner.tx >= -1000);
  assert.ok(corner.ty <= 0 && corner.ty >= -800);

  // Panning far past top-left or bottom-right must clamp tightly to image bounds.
  const clampedTopLeft = clampZoomPan(500, 500, 2, vpW, vpH, content);
  assert.equal(clampedTopLeft.tx, 0);
  assert.equal(clampedTopLeft.ty, 0);

  const clampedBottomRight = clampZoomPan(-5000, -5000, 2, vpW, vpH, content);
  assert.equal(clampedBottomRight.tx, -1000);
  assert.equal(clampedBottomRight.ty, -800);
});

test("computeAnchoredZoom resets cleanly to identity at scale 1", () => {
  const res = computeAnchoredZoom(
    400,
    300,
    { scale: 2, tx: -300, ty: -200 },
    1,
    1000,
    800,
    { left: 0, top: 0, width: 1000, height: 800 }
  );
  assert.deepEqual(res, { scale: 1, tx: 0, ty: 0 });
});

test("navigation speed maps monotonically across 1..10", () => {
  const slowMult = computeVerticalSpeedMultiplier(1);
  const midMult = computeVerticalSpeedMultiplier(5);
  const fastMult = computeVerticalSpeedMultiplier(10);
  assert.ok(slowMult < midMult && midMult < fastMult);
});

test("detectWebtoonFromDimensions distinguishes tall webtoons from standard manga without single-banner false positives", () => {
  const tall = detectWebtoonFromDimensions([
    { index: 0, width: 800, height: 3200 },
    { index: 1, width: 800, height: 2800 },
    { index: 2, width: 800, height: 3500 },
  ]);
  assert.equal(tall.decided, true);
  assert.equal(tall.isWebtoon, true);
  assert.equal(tall.detectedLayout, "webtoon");

  const standard = detectWebtoonFromDimensions([
    { index: 0, width: 1000, height: 1450 },
    { index: 1, width: 1000, height: 1420 },
    { index: 2, width: 1000, height: 1400 },
  ]);
  assert.equal(standard.decided, true);
  assert.equal(standard.isWebtoon, false);
  assert.equal(standard.detectedLayout, "manga");

  // Single tall banner sharing width inside standard manga MUST NOT false-positive as Webtoon!
  const singleTallBannerSameWidth = detectWebtoonFromDimensions([
    { index: 0, width: 800, height: 1200 },
    { index: 1, width: 800, height: 1300 },
    { index: 2, width: 800, height: 2400 },
  ]);
  assert.equal(singleTallBannerSameWidth.decided, true);
  assert.equal(singleTallBannerSameWidth.isWebtoon, false);
  assert.equal(singleTallBannerSameWidth.detectedLayout, "manga");

  // Cover page + 2 consecutive tall strips sharing width continuity classifies as Webtoon.
  const consecutiveStrips = detectWebtoonFromDimensions([
    { index: 0, width: 800, height: 1200 },
    { index: 1, width: 800, height: 2200 },
    { index: 2, width: 800, height: 2500 },
  ]);
  assert.equal(consecutiveStrips.decided, true);
  assert.equal(consecutiveStrips.isWebtoon, true);
  assert.equal(consecutiveStrips.detectedLayout, "webtoon");

  // Mismatched-width tall credits banner inside standard manga stays Manga.
  const mangaWithBanner = detectWebtoonFromDimensions([
    { index: 0, width: 1000, height: 1450 },
    { index: 1, width: 1000, height: 1420 },
    { index: 2, width: 520, height: 1500 },
  ]);
  assert.equal(mangaWithBanner.decided, true);
  assert.equal(mangaWithBanner.isWebtoon, false);
  assert.equal(mangaWithBanner.detectedLayout, "manga");
});

test("resolveFloatingPositions mirrors and remaps all FABs into lower thumb zone in One-Handed mode", () => {
  const bounds = computeFloatingBounds(
    390,
    844,
    {
      cutoutTop: 24,
      cutoutBottom: 16,
      cutoutLeft: 0,
      cutoutRight: 0,
      gestureLeft: 12,
      gestureRight: 12,
      imeBottom: 0,
    },
    { hasBottomNav: true, topToolbarHeightPx: 56 }
  );

  const requests = [
    { id: "orientationLock", position: { edge: "right" as const, verticalPercent: 25, horizontalOffsetPx: 16 } },
    { id: "readerSettings", position: { edge: "right" as const, verticalPercent: 68, horizontalOffsetPx: 16 } },
    { id: "scrollToTop", position: { edge: "left" as const, verticalPercent: 82, horizontalOffsetPx: 16 } },
  ];

  // Default mode preserves each control's configured edge.
  const defaultPlaced = resolveFloatingPositions(requests, bounds, "default");
  assert.equal(defaultPlaced.find((p) => p.id === "scrollToTop")?.edge, "left");
  assert.equal(defaultPlaced.find((p) => p.id === "readerSettings")?.edge, "right");

  // Left one-handed mode moves ALL controls to left edge within lower 55%..88% thumb zone without overlap.
  const leftPlaced = resolveFloatingPositions(requests, bounds, "left").sort((a, b) => a.topPx - b.topPx);
  assert.equal(leftPlaced.length, 3);
  for (const item of leftPlaced) {
    assert.equal(item.edge, "left");
    const centerPct = ((item.topPx + item.sizePx / 2) / bounds.height) * 100;
    assert.ok(centerPct >= 52 && centerPct <= 90, `expected thumb reach %, got ${centerPct.toFixed(1)}%`);
  }
  for (let i = 1; i < leftPlaced.length; i += 1) {
    assert.ok(
      leftPlaced[i].topPx >= leftPlaced[i - 1].topPx + leftPlaced[i - 1].sizePx + 10,
      "stacked one-handed buttons must not overlap"
    );
  }

  // Right one-handed mode moves ALL controls to right edge.
  const rightPlaced = resolveFloatingPositions(requests, bounds, "right");
  assert.ok(rightPlaced.every((p) => p.edge === "right"));

  // Helper bounds check.
  assert.equal(mapToOneHandedThumbPercent(10), 55);
  assert.equal(mapToOneHandedThumbPercent(90), 88);

  // Reader AI pill reserve keeps floating controls strictly above bottom-corner AI pill.
  const readerBounds = computeFloatingBounds(
    390,
    844,
    {
      cutoutTop: 24,
      cutoutBottom: 16,
      cutoutLeft: 0,
      cutoutRight: 0,
      gestureLeft: 12,
      gestureRight: 12,
      imeBottom: 0,
    },
    { hasBottomNav: true, topToolbarHeightPx: 58, reserveBottomPx: 54 }
  );
  const readerPlaced = resolveFloatingPositions(requests, readerBounds, "right");
  for (const item of readerPlaced) {
    assert.ok(
      item.topPx + item.sizePx <= readerBounds.height - readerBounds.bottomInsetPx,
      "reader FABs must stay clear above bottom toolbar and ReaderAiPill"
    );
  }
});

