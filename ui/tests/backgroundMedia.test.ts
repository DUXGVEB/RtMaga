import assert from "node:assert/strict";
import test from "node:test";
import {
  bgMediaUrl,
  computeCropGeometry,
  DEFAULT_BACKGROUND_BLUR_PX,
  MAX_BACKGROUND_BLUR_PX,
  needsBackgroundPerformanceWarning,
  normalizeCustomBackground,
} from "../src/lib/backgroundMedia.ts";

test("needsBackgroundPerformanceWarning enforces >=4K for images and >=2K or >=60fps for videos", () => {
  assert.equal(needsBackgroundPerformanceWarning("image", 1920, 1080, null), false);
  assert.equal(needsBackgroundPerformanceWarning("image", 2560, 1440, null), false);
  assert.equal(needsBackgroundPerformanceWarning("image", 3840, 2160, null), true);
  assert.equal(needsBackgroundPerformanceWarning("image", 2160, 3840, null), true);
  assert.equal(needsBackgroundPerformanceWarning("image", 4000, 1800, null), true);

  assert.equal(needsBackgroundPerformanceWarning("video", 1920, 1080, 30), false);
  assert.equal(needsBackgroundPerformanceWarning("video", 1920, 1080, 59.94), true);
  assert.equal(needsBackgroundPerformanceWarning("video", 1920, 1080, 60), true);
  assert.equal(needsBackgroundPerformanceWarning("video", 2560, 1440, 30), true);
  assert.equal(needsBackgroundPerformanceWarning("video", 1440, 2560, 24), true);
  assert.equal(needsBackgroundPerformanceWarning("none", 7680, 4320, 120), false);
});

test("normalizeCustomBackground clamps blur bounds and clears incomplete media state", () => {
  const def = normalizeCustomBackground(undefined);
  assert.equal(def.kind, "none");
  assert.equal(def.lightBlurPx, DEFAULT_BACKGROUND_BLUR_PX);
  assert.equal(def.darkBlurPx, DEFAULT_BACKGROUND_BLUR_PX);
  assert.equal(def.videoMuted, true);

  const clamped = normalizeCustomBackground({
    kind: "video",
    fileName: "bg_2.mp4",
    mimeType: "video/mp4",
    revision: 2,
    lightBlurPx: 99,
    darkBlurPx: -4,
    videoMuted: false,
  });
  assert.equal(clamped.lightBlurPx, MAX_BACKGROUND_BLUR_PX);
  assert.equal(clamped.darkBlurPx, 0);
  assert.equal(clamped.videoMuted, false);

  const missingFile = normalizeCustomBackground({
    kind: "image",
    fileName: "   ",
  });
  assert.equal(missingFile.kind, "none");
  assert.equal(missingFile.fileName, null);
});

test("computeCropGeometry clamps pan within cover bounds and computes exact source crop", () => {
  const centered = computeCropGeometry(2000, 1000, 200, 400, 1, 0, 0);
  assert.equal(centered.displayH, 400);
  assert.equal(centered.displayW, 800);
  assert.equal(centered.maxOffsetX, 300);
  assert.equal(centered.maxOffsetY, 0);
  assert.equal(Math.round(centered.sx), 750);
  assert.equal(Math.round(centered.sy), 0);
  assert.equal(Math.round(centered.sw), 500);
  assert.equal(Math.round(centered.sh), 1000);

  const extremePan = computeCropGeometry(2000, 1000, 200, 400, 1, 9999, -9999);
  assert.equal(extremePan.offsetX, 300);
  assert.equal(extremePan.offsetY, 0);
  assert.equal(Math.round(extremePan.sx), 0);
});

test("bgMediaUrl formats active and staging URLs with cache revision", () => {
  const active = bgMediaUrl("active", "bg_3.jpg", 3);
  assert.ok(active.endsWith("/active/bg_3.jpg?v=3"));
  const staging = bgMediaUrl("staging", "stage_1.png");
  assert.ok(staging.endsWith("/staging/stage_1.png"));
});
