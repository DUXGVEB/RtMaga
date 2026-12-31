import assert from "node:assert/strict";
import fs from "node:fs";
import { registerHooks } from "node:module";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";

registerHooks({
  resolve(specifier, context, nextResolve) {
    try {
      return nextResolve(specifier, context);
    } catch (err) {
      if (specifier.startsWith(".") && context.parentURL && !specifier.endsWith(".ts")) {
        const parentPath = fileURLToPath(context.parentURL);
        const candidate = path.resolve(path.dirname(parentPath), `${specifier}.ts`);
        if (fs.existsSync(candidate)) {
          return { shortCircuit: true, url: pathToFileURL(candidate).href };
        }
      }
      throw err;
    }
  },
});

const {
  applyTiltPointer,
  createTiltSpringState,
  evalTiltCurve,
  getTiltCss,
  setTiltPressing,
  stepTiltSpring,
  TILT_HOLD_MS,
  TILT_MAX_DEG,
  TILT_SOFTNESS,
} = await import("../src/lib/flexcard/touchTilt.ts");
const {
  resolveFlexCardFooterLines,
  truncateWithEllipsis,
  wrapLines,
} = await import("../src/lib/flexcard/renderFlexCardPng.ts");
const {
  createDefaultFlexCardLayout,
  createDefaultFlexCardVisibility,
  normalizeFlexCardTags,
} = await import("../src/lib/flexcard/types.ts");

test("tilt curve is flat at center and steep near edges", () => {
  assert.equal(evalTiltCurve(0), 0);
  assert.equal(evalTiltCurve(1), 1);
  assert.ok(evalTiltCurve(0.5) < 0.2);
});

test("pointer at center yields zero rotation while edges tilt toward pointer", () => {
  const state = createTiltSpringState();
  applyTiltPointer(state, 100, 75, 200, 150);
  assert.equal(state.targetRotX, 0);
  assert.equal(state.targetRotY, 0);

  applyTiltPointer(state, 200, 0, 200, 150);
  assert.equal(state.targetRotY, TILT_MAX_DEG);
  assert.equal(state.targetRotX, TILT_MAX_DEG);
  assert.equal(state.targetGlow, 1);
});

test("spring converges back to rest and settles after release", () => {
  const state = createTiltSpringState();
  setTiltPressing(state, true);
  applyTiltPointer(state, 190, 10, 200, 150);
  for (let i = 0; i < 40; i += 1) {
    stepTiltSpring(state);
  }
  assert.ok(state.currentRotY > 1);
  assert.ok(state.currentScale < 1);

  setTiltPressing(state, false);
  let settled = false;
  for (let i = 0; i < 400; i += 1) {
    if (!stepTiltSpring(state)) {
      settled = true;
      break;
    }
  }
  assert.equal(settled, true);
  assert.equal(state.currentRotX, 0);
  assert.equal(state.currentRotY, 0);
  assert.equal(state.currentScale, 1);
  assert.equal(state.currentGlow, 0);
});

test("default FlexCard layout centers cover on left with empty offsets", () => {
  const layout = createDefaultFlexCardLayout();
  assert.deepEqual(layout, {
    coverX: 50,
    coverY: 50,
    coverScale: 1,
    coverSide: "left",
    offsets: {},
  });
});

test("default FlexCard visibility enables all sections and normalizeFlexCardTags deduplicates", () => {
  assert.deepEqual(createDefaultFlexCardVisibility(), {
    cover: true,
    genre: true,
    tags: true,
    desc: true,
    stats: true,
    qr: true,
    progress: true,
  });
  assert.deepEqual(
    normalizeFlexCardTags(["Action, Fantasy", "fantasy; Romance", "  Action | Comedy "]),
    ["Action", "Fantasy", "Romance", "Comedy"]
  );
  assert.deepEqual(normalizeFlexCardTags(["", "  , ; "]), []);
});

test("getTiltCss emits compositor-friendly glareTransform mapped from pointer percentage", () => {
  const state = createTiltSpringState();
  assert.equal(getTiltCss(state).glareTransform, "translate3d(0.00%, 0.00%, 0)");

  state.currentPctX = 100;
  state.currentPctY = 0;
  assert.equal(getTiltCss(state).glareTransform, "translate3d(25.00%, -25.00%, 0)");

  state.currentPctX = 0;
  state.currentPctY = 100;
  assert.equal(getTiltCss(state).glareTransform, "translate3d(-25.00%, 25.00%, 0)");
});

test("truncateWithEllipsis fits maxWidth cleanly and handles edge cases", () => {
  const mockCtx = {
    measureText: (text: string) => ({ width: text.length * 10 }) as TextMetrics,
  };
  assert.equal(truncateWithEllipsis(mockCtx, "", 100), "");
  assert.equal(truncateWithEllipsis(mockCtx, "example.com/manga", 0), "");
  assert.equal(truncateWithEllipsis(mockCtx, "example.com/manga", 5), "");
  assert.equal(truncateWithEllipsis(mockCtx, "short", 100), "short");
  const clipped = truncateWithEllipsis(
    mockCtx,
    "example.com/very-long-manga-title-slug-that-must-never-squish",
    120
  );
  assert.ok(clipped.endsWith("…"));
  assert.ok(mockCtx.measureText(clipped).width <= 120);
  assert.equal(clipped, "example.com…");
});

test("tilt sensitivity engages fast on touch-hold and responds clearly near mid-card", () => {
  assert.ok(TILT_HOLD_MS <= 120);
  assert.ok(TILT_MAX_DEG >= 28);
  assert.ok(TILT_SOFTNESS <= 55);
  assert.ok(evalTiltCurve(0.5) >= 0.16 && evalTiltCurve(0.5) < 0.2);
});

test("FlexCard hides Scan to read label when QR is hidden or missing", () => {
  const hidden = resolveFlexCardFooterLines(false, true, "Scan to read", "https://reader.example.org/m/1");
  assert.equal(hidden.showScanLabel, false);
  assert.equal(hidden.scanLabel, null);
  assert.equal(hidden.displayUrl, "reader.example.org/m/1");

  const missingSvg = resolveFlexCardFooterLines(true, false, "Scan to read", "https://reader.example.org/m/1");
  assert.equal(missingSvg.showScanLabel, false);
  assert.equal(missingSvg.scanLabel, null);

  const visible = resolveFlexCardFooterLines(true, true, "Scan to read", "https://reader.example.org/m/1");
  assert.equal(visible.showScanLabel, true);
  assert.equal(visible.scanLabel, "Scan to read");
  assert.equal(visible.displayUrl, "reader.example.org/m/1");
});

test("FlexCard comment wrapLines supports up to 5 lines and clips overflow with ellipsis", () => {
  const mockCtx = {
    measureText: (text: string) => ({ width: text.length * 10 }) as TextMetrics,
  };
  const comment =
    "Great pacing and sharp paneling throughout the arc with memorable character moments and crisp artwork in every chapter.";
  const lines = wrapLines(mockCtx, comment, 180, 5);
  assert.equal(lines.length, 5);
  assert.ok(lines[4].endsWith("…"));
  for (const line of lines) {
    assert.ok(mockCtx.measureText(line).width <= 180);
  }
});
