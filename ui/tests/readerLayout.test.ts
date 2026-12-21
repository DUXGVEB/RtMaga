import assert from "node:assert/strict";
import test from "node:test";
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

  const mappedX = px * res.scale + res.tx;
  const mappedY = py * res.scale + res.ty;
  assert.ok(Math.abs(mappedX - px) < 0.05, `expected mappedX=${mappedX} to equal px=${px}`);
  assert.ok(Math.abs(mappedY - py) < 0.05, `expected mappedY=${mappedY} to equal py=${py}`);
});

test("computeAnchoredZoom clamps edges so scaled image never leaves empty viewport gap", () => {
  const vpW = 1000;
  const vpH = 800;
  const content = { left: 0, top: 0, width: 1000, height: 800 };

  const corner = computeAnchoredZoom(10, 10, { scale: 1, tx: 0, ty: 0 }, 2, vpW, vpH, content);
  assert.ok(corner.tx <= 0 && corner.tx >= -1000);
  assert.ok(corner.ty <= 0 && corner.ty >= -800);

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

  const singleTallBannerSameWidth = detectWebtoonFromDimensions([
    { index: 0, width: 800, height: 1200 },
    { index: 1, width: 800, height: 1300 },
    { index: 2, width: 800, height: 2400 },
  ]);
  assert.equal(singleTallBannerSameWidth.decided, true);
  assert.equal(singleTallBannerSameWidth.isWebtoon, false);
  assert.equal(singleTallBannerSameWidth.detectedLayout, "manga");

  const consecutiveStrips = detectWebtoonFromDimensions([
    { index: 0, width: 800, height: 1200 },
    { index: 1, width: 800, height: 2200 },
    { index: 2, width: 800, height: 2500 },
  ]);
  assert.equal(consecutiveStrips.decided, true);
  assert.equal(consecutiveStrips.isWebtoon, true);
  assert.equal(consecutiveStrips.detectedLayout, "webtoon");

  const mangaWithBanner = detectWebtoonFromDimensions([
    { index: 0, width: 1000, height: 1450 },
    { index: 1, width: 1000, height: 1420 },
    { index: 2, width: 520, height: 1500 },
  ]);
  assert.equal(mangaWithBanner.decided, true);
  assert.equal(mangaWithBanner.isWebtoon, false);
  assert.equal(mangaWithBanner.detectedLayout, "manga");
});
