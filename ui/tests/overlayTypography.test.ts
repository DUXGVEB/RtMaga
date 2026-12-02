import assert from "node:assert/strict";
import test from "node:test";
import {
  clampUnit,
  computeOverlayTypography,
  hasVietnameseDiacritics,
  normalizeRect,
  rectToPercentStyle,
  wrapTextToWidth,
} from "../src/lib/overlayTypography.ts";

test("clampUnit clamps out-of-range and non-finite values to [0, 1]", () => {
  assert.equal(clampUnit(-0.2), 0);
  assert.equal(clampUnit(1.5), 1);
  assert.equal(clampUnit(0.42), 0.42);
  assert.equal(clampUnit(Number.NaN), 0);
  assert.equal(clampUnit(Number.POSITIVE_INFINITY), 0);
});

test("normalizeRect prefers valid normalized rect and falls back to bbox / 1000", () => {
  const fromRect = normalizeRect({ x: 0.1, y: 0.2, w: 0.3, h: 0.4 }, [0, 0, 500, 500]);
  assert.deepEqual(fromRect, { x: 0.1, y: 0.2, w: 0.3, h: 0.4 });

  const fromBbox = normalizeRect({ x: 0, y: 0, w: 0, h: 0 }, [100, 200, 500, 600]);
  assert.ok(Math.abs(fromBbox.x - 0.1) < 1e-6);
  assert.ok(Math.abs(fromBbox.y - 0.2) < 1e-6);
  assert.ok(Math.abs(fromBbox.w - 0.4) < 1e-6);
  assert.ok(Math.abs(fromBbox.h - 0.4) < 1e-6);

  const clamped = normalizeRect({ x: 0.85, y: 0.9, w: 0.5, h: 0.5 }, null);
  assert.ok(clamped.x + clamped.w <= 1.000001);
  assert.ok(clamped.y + clamped.h <= 1.000001);
});

test("rectToPercentStyle formats percentage CSS coordinates", () => {
  const style = rectToPercentStyle({ x: 0.125, y: 0.25, w: 0.5, h: 0.3 });
  assert.equal(style, "left: 12.50%; top: 25.00%; width: 50.00%; height: 30.00%;");
});

test("hasVietnameseDiacritics detects Vietnamese stacked diacritics", () => {
  assert.equal(hasVietnameseDiacritics("Xin chào thế giới!"), true);
  assert.equal(hasVietnameseDiacritics("Tiếng Việt có dấu nặng ệ ậ ồ"), true);
  assert.equal(hasVietnameseDiacritics("Hello world 123"), false);
});

test("wrapTextToWidth wraps long sentences and breaks oversized words", () => {
  const lines = wrapTextToWidth("Xin chào các bạn hôm nay trời rất đẹp", 90, 12);
  assert.ok(lines.length >= 2);

  const unbroken = wrapTextToWidth("Supercalifragilisticexpialidocious", 50, 12);
  assert.ok(unbroken.length >= 2);
});

test("computeOverlayTypography fits Vietnamese text without vertical overflow", () => {
  const rect = { x: 0.1, y: 0.1, w: 0.28, h: 0.16 };
  const result = computeOverlayTypography(
    "Tôi không thể tin được chuyện này lại xảy ra nhanh như vậy!",
    rect,
    800,
    1200
  );

  assert.equal(result.lineHeight, 1.24);
  assert.ok(result.fontSizePx >= 9 && result.fontSizePx <= 20);
  assert.ok(result.lines.length >= 1);
  assert.equal(result.fits, true);

  const boxH = rect.h * 1200 - 6;
  const renderedH = result.lines.length * result.fontSizePx * result.lineHeight;
  assert.ok(renderedH <= boxH + 0.5);
});
