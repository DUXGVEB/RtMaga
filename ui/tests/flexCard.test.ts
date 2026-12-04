import assert from "node:assert/strict";
import test from "node:test";
import {
  FLEX_NOTE_BUDGET_MAX,
  FLEX_NOTE_BUDGET_MIN,
  RADIANT_GIF_FRAME_COUNT,
  RADIANT_GIF_FRAME_DELAY_MS,
  RADIANT_GIF_LOOP_DURATION_MS,
  buildFlexCardFilename,
  canExportRadiantGif,
  computeCoverCropRect,
  computeFlexCardLayout,
  computeFlexContrastTheme,
  computePersonalNoteBudget,
  extractCoverPaletteFromRgba,
  formatPersonalNotePreview,
  hasValidAgeRating,
  inferScanlationGroup,
  isReadingCompleted,
  packGifBinaryEnvelope,
  packMediaBinaryEnvelope,
  renderFlexCardToContext,
  resolveFlexCardRenderState,
  resolveGifDimensions,
  resolveStaticDimensions,
  type FlexCanvasContext,
  type FlexCardComposerState,
} from "../src/lib/flexCard.ts";

function makeSampleState(overrides: Partial<FlexCardComposerState> = {}): FlexCardComposerState {
  return {
    title: "Frieren: Beyond Journey's End",
    aspectRatio: "4:5",
    bgMode: "radiant",
    bgColor: "#1b1d2e",
    textScale: 1,
    dropShadowsEnabled: true,
    selectedTags: ["Fantasy", "Adventure", "Drama"],
    totalChapters: 120,
    chaptersRead: 120,
    showChapterStats: true,
    status: "Ongoing",
    showStatus: true,
    scanlationGroup: "Kirei Cake",
    showScanlationGroup: true,
    ageRating: "13+",
    showAgeRating: true,
    personalNote: "Quietly unforgettable melancholy and warmth.",
    showPersonalNote: true,
    coverTransform: { zoom: 1, panX: 0, panY: 0 },
    ...overrides,
  };
}

test("computeFlexContrastTheme adapts text color and Rt-Maga logo variant by WCAG luminance", () => {
  const darkSolid = computeFlexContrastTheme("solid", "#10121c");
  assert.equal(darkSolid.isLightBackground, false);
  assert.equal(darkSolid.logoVariant, "light");
  assert.equal(darkSolid.textPrimary, "#f8fafc");
  assert.ok(darkSolid.contrastRatio > 10);

  const brightSolid = computeFlexContrastTheme("solid", "#f8fafc");
  assert.equal(brightSolid.isLightBackground, true);
  assert.equal(brightSolid.logoVariant, "dark");
  assert.equal(brightSolid.textPrimary, "#101116");
  assert.ok(brightSolid.contrastRatio > 10);

  const brightYellow = computeFlexContrastTheme("solid", "#fde047");
  assert.equal(brightYellow.isLightBackground, true);
  assert.equal(brightYellow.logoVariant, "dark");

  const darkRadiant = computeFlexContrastTheme("radiant", "#17142e");
  assert.equal(darkRadiant.isLightBackground, false);
  assert.equal(darkRadiant.logoVariant, "light");

  const lightRadiant = computeFlexContrastTheme("radiant", "#f6e7cb");
  assert.equal(lightRadiant.isLightBackground, true);
  assert.equal(lightRadiant.logoVariant, "dark");
});

test("personal note budget stays strictly within 150-200 chars and shrinks monotonically as card gets denser", () => {
  const roomyStory = computePersonalNoteBudget({
    aspectRatio: "9:16",
    textScale: 0.85,
    titleLength: 12,
    selectedTagCount: 0,
    showChapterStats: false,
    showStatus: false,
    hasStatus: false,
    showScanlationGroup: false,
    hasScanlationGroup: false,
    showAgeRating: false,
    hasAgeRating: false,
  });
  const densePost = computePersonalNoteBudget({
    aspectRatio: "4:5",
    textScale: 1.25,
    titleLength: 42,
    selectedTagCount: 8,
    showChapterStats: true,
    showStatus: true,
    hasStatus: true,
    showScanlationGroup: true,
    hasScanlationGroup: true,
    showAgeRating: true,
    hasAgeRating: true,
  });
  const midPost = computePersonalNoteBudget({
    aspectRatio: "4:5",
    textScale: 1.0,
    titleLength: 20,
    selectedTagCount: 3,
    showChapterStats: true,
    showStatus: true,
    hasStatus: true,
    showScanlationGroup: false,
    hasScanlationGroup: false,
    showAgeRating: false,
    hasAgeRating: false,
  });

  assert.equal(roomyStory, FLEX_NOTE_BUDGET_MAX);
  assert.equal(densePost, FLEX_NOTE_BUDGET_MIN);
  assert.ok(roomyStory >= midPost && midPost >= densePost);
  assert.ok(midPost >= FLEX_NOTE_BUDGET_MIN && midPost <= FLEX_NOTE_BUDGET_MAX);
});

test("formatPersonalNotePreview never mutates raw user input and truncates only rendered preview with ...", () => {
  const original = "A".repeat(192);
  const fits = formatPersonalNotePreview(original, 195);
  assert.equal(fits.rawText, original);
  assert.equal(fits.displayedText, original);
  assert.equal(fits.isOverflowing, false);
  assert.equal(fits.overflowChars, 0);

  // User increases text scale or turns on tags -> budget shrinks to 156 AFTER input
  const shrunk = formatPersonalNotePreview(original, 156);
  assert.equal(shrunk.rawText, original, "raw input must remain completely intact");
  assert.equal(shrunk.isOverflowing, true);
  assert.equal(shrunk.overflowChars, 36);
  assert.ok(shrunk.displayedText.endsWith("..."));
  assert.ok(Array.from(shrunk.displayedText).length <= 156);
});

test("typography-only scaling strictly locks cover, padding, card radius, and ~1/3 Rt-Maga brand lockup", () => {
  const small = computeFlexCardLayout(1080, 1350, "4:5", 0.85, false);
  const normal = computeFlexCardLayout(1080, 1350, "4:5", 1.0, false);
  const large = computeFlexCardLayout(1080, 1350, "4:5", 1.25, false);

  // Strictly locked non-text geometry
  assert.deepEqual(small.coverRect, normal.coverRect);
  assert.deepEqual(large.coverRect, normal.coverRect);
  assert.equal(small.cardRadius, normal.cardRadius);
  assert.equal(large.cardRadius, normal.cardRadius);
  assert.equal(small.padX, normal.padX);
  assert.equal(large.padX, normal.padX);
  assert.equal(small.padY, normal.padY);
  assert.equal(large.padY, normal.padY);

  // Strictly locked anti-crop brand lockup (~1/3 of BASE title size, anchored beneath title)
  assert.equal(small.brandAnchor, "beneath_title");
  assert.equal(small.brandIconSize, normal.brandIconSize);
  assert.equal(large.brandIconSize, normal.brandIconSize);
  assert.equal(small.brandFontSize, normal.brandFontSize);
  assert.equal(large.brandFontSize, normal.brandFontSize);
  assert.equal(small.brandLockupHeight, normal.brandLockupHeight);
  assert.equal(large.brandLockupHeight, normal.brandLockupHeight);

  const brandScaleRatio = normal.brandFontSize / normal.baseTitleFontSize;
  assert.ok(
    Math.abs(brandScaleRatio - 1 / 3) < 0.01,
    `brand font size should be ~1/3 of base title size, got ${brandScaleRatio}`
  );

  // Text elements scale monotonically with textScale
  assert.ok(small.titleFontSize < normal.titleFontSize && normal.titleFontSize < large.titleFontSize);
  assert.ok(small.metaFontSize < normal.metaFontSize && normal.metaFontSize < large.metaFontSize);
  assert.ok(small.tagFontSize < normal.tagFontSize && normal.tagFontSize < large.tagFontSize);
  assert.ok(small.noteFontSize < normal.noteFontSize && normal.noteFontSize < large.noteFontSize);
});

test("Radiant GIF mode requires Radiant bg and strictly strips tags, stats, review, age rating, and metadata", () => {
  assert.equal(canExportRadiantGif("solid"), false);
  assert.equal(canExportRadiantGif("radiant"), true);

  assert.throws(
    () => resolveFlexCardRenderState(makeSampleState({ bgMode: "solid" }), "radiant_gif"),
    /Radiant background mode/
  );

  const gifState = resolveFlexCardRenderState(makeSampleState({ bgMode: "radiant" }), "radiant_gif");
  assert.equal(gifState.target, "radiant_gif");
  assert.equal(gifState.includeCover, true);
  assert.equal(gifState.includeAnimatedRadiantBg, true);
  assert.equal(gifState.includeTitle, true);
  assert.equal(gifState.includeBrandLockup, true);
  assert.equal(gifState.brandAnchor, "beneath_title");

  // Strictly stripped extra metadata
  assert.deepEqual(gifState.selectedTags, []);
  assert.equal(gifState.showChapterStats, false);
  assert.equal(gifState.status, null);
  assert.equal(gifState.scanlationGroup, null);
  assert.equal(gifState.ageRating, null);
  assert.equal(gifState.personalNoteDisplayed, "");

  // Exact ~2.4s seamless loop cadence (40 frames * 60ms = 2400ms, 16.67 fps)
  assert.equal(RADIANT_GIF_FRAME_COUNT, 40);
  assert.equal(RADIANT_GIF_FRAME_DELAY_MS, 60);
  assert.equal(RADIANT_GIF_LOOP_DURATION_MS, 2400);
});

test("age rating is strictly omitted whenever metadata provides no rating, and completion badge auto-triggers at 100%", () => {
  assert.equal(hasValidAgeRating(null), false);
  assert.equal(hasValidAgeRating(undefined), false);
  assert.equal(hasValidAgeRating("   "), false);
  assert.equal(hasValidAgeRating("16+"), true);

  const noRating = resolveFlexCardRenderState(
    makeSampleState({ ageRating: "   ", showAgeRating: true }),
    "static"
  );
  assert.equal(noRating.ageRating, null);
  assert.equal(noRating.includeBrandLockup, true);
  assert.equal(noRating.bakeChromaticAberration, true);

  assert.equal(isReadingCompleted(120, 120), true);
  assert.equal(isReadingCompleted(119, 120), false);
  assert.equal(isReadingCompleted(0, 0), false);

  assert.equal(
    inferScanlationGroup(null, [
      { scanlationGroup: "Alpha Scans" },
      { scanlationGroup: "Beta Team" },
      { scanlationGroup: "Alpha Scans" },
    ]),
    "Alpha Scans"
  );
  assert.equal(
    inferScanlationGroup("Official", [{ scanlationGroup: "Alpha Scans" }]),
    "Official"
  );
});

test("resolution presets, palette extraction, cover crop, and binary IPC envelopes behave deterministically", () => {
  assert.deepEqual(resolveStaticDimensions("4:5", "720p"), { width: 720, height: 900 });
  assert.deepEqual(resolveStaticDimensions("4:5", "1080p"), { width: 1080, height: 1350 });
  assert.deepEqual(resolveStaticDimensions("9:16", "2K"), { width: 1440, height: 2560 });
  assert.deepEqual(resolveStaticDimensions("9:16", "4K"), { width: 2160, height: 3840 });

  assert.deepEqual(resolveGifDimensions("4:5", "360p"), { width: 360, height: 450 });
  assert.deepEqual(resolveGifDimensions("9:16", "480p"), { width: 480, height: 854 });

  // Synthetic 4x4 cover with distinct crimson and teal regions
  const rgba = new Uint8ClampedArray(4 * 4 * 4);
  for (let i = 0; i < 16; i += 1) {
    const off = i * 4;
    if (i < 8) {
      rgba[off] = 220;
      rgba[off + 1] = 30;
      rgba[off + 2] = 70;
    } else {
      rgba[off] = 20;
      rgba[off + 1] = 160;
      rgba[off + 2] = 180;
    }
    rgba[off + 3] = 255;
  }
  const palette = extractCoverPaletteFromRgba(rgba, 4, 4, 4);
  assert.ok(palette.length >= 2);
  assert.ok(palette.every((hex) => /^#[0-9a-f]{6}$/.test(hex)));

  const crop = computeCoverCropRect(1000, 1400, 400, 560, { zoom: 2, panX: 0, panY: 0 });
  assert.equal(Math.round(crop.sw), 500);
  assert.equal(Math.round(crop.sh), 700);
  assert.equal(Math.round(crop.sx), 250);
  assert.equal(Math.round(crop.sy), 350);

  const gifEnv = packGifBinaryEnvelope(32, 40, 2, 60, new Uint8Array(32 * 40 * 4 * 2));
  const dv = new DataView(gifEnv.buffer);
  assert.equal(dv.getUint32(0, true), 32);
  assert.equal(dv.getUint32(4, true), 40);
  assert.equal(dv.getUint32(8, true), 2);
  assert.equal(dv.getUint32(12, true), 60);

  const mediaEnv = packMediaBinaryEnvelope(
    buildFlexCardFilename("Solo Leveling!", "png"),
    "image/png",
    new Uint8Array([0x89, 0x50, 0x4e, 0x47])
  );
  const mdv = new DataView(mediaEnv.buffer);
  const metaLen = mdv.getUint32(0, true);
  const meta = JSON.parse(new TextDecoder().decode(mediaEnv.slice(4, 4 + metaLen)));
  assert.equal(meta.fileName, "rtmaga_solo_leveling_flex.png");
  assert.equal(meta.mimeType, "image/png");
});

test("renderFlexCardToContext preserves personalNote within bounds at textScale=1.25 and avoids getImageData readbacks", () => {
  const renderedTexts: { text: string; y: number }[] = [];
  let getImageDataCalls = 0;

  const stubGradient = { addColorStop() {} };
  const mockCtx = {
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 1,
    font: "16px sans-serif",
    textAlign: "left",
    textBaseline: "alphabetic",
    shadowColor: "transparent",
    shadowBlur: 0,
    shadowOffsetX: 0,
    shadowOffsetY: 0,
    globalCompositeOperation: "source-over",
    globalAlpha: 1,
    save() {},
    restore() {},
    beginPath() {},
    closePath() {},
    moveTo() {},
    lineTo() {},
    quadraticCurveTo() {},
    bezierCurveTo() {},
    arcTo() {},
    arc() {},
    clip() {},
    fill() {},
    stroke() {},
    rect() {},
    fillRect() {},
    clearRect() {},
    drawImage() {},
    translate() {},
    scale() {},
    measureText(text: string) {
      const m = this.font.match(/(\d+(?:\.\d+)?)px/);
      const size = m ? Number(m[1]) : 16;
      return { width: text.length * size * 0.56 };
    },
    fillText(text: string, _x: number, y: number) {
      renderedTexts.push({ text, y });
    },
    createLinearGradient() {
      return stubGradient;
    },
    createRadialGradient() {
      return stubGradient;
    },
    getImageData() {
      getImageDataCalls += 1;
      throw new Error("getImageData must not be invoked during Flex Card rendering");
    },
    putImageData() {
      throw new Error("putImageData must not be invoked during Flex Card rendering");
    },
  } as unknown as FlexCanvasContext;

  const denseState = makeSampleState({
    aspectRatio: "4:5",
    textScale: 1.25,
    title: "Extremely Long Synthetic Manga Title For Dense Flex Card Overflow Verification",
    selectedTags: [
      "Fantasy",
      "Adventure",
      "Drama",
      "Action",
      "Mystery",
      "Psychological",
      "Supernatural",
      "Historical",
    ],
    personalNote: "SENTINEL_NOTE_VISIBLE_AT_MAX_SCALE",
    showPersonalNote: true,
    showChapterStats: true,
    showStatus: true,
    showScanlationGroup: true,
    showAgeRating: true,
  });

  const resolved = resolveFlexCardRenderState(denseState, "static");
  const width = 1080;
  const height = 1350;
  renderFlexCardToContext(
    mockCtx,
    { naturalWidth: 800, naturalHeight: 1200 },
    {
      resolved,
      width,
      height,
      labels: {
        chaptersUnit: "chapters",
        completedBadge: "Completed",
        agePrefix: "Rated",
        statusLabel: "Ongoing",
      },
    }
  );

  assert.equal(getImageDataCalls, 0, "Chromatic edge baking must not call CPU getImageData");
  const noteDraw = renderedTexts.find((entry) =>
    entry.text.includes("SENTINEL_NOTE_VISIBLE_AT_MAX_SCALE")
  );
  assert.ok(noteDraw, "personalNote must remain rendered even at textScale=1.25 with all badges/tags");
  assert.ok(
    noteDraw.y < height - 20,
    `personalNote y=${noteDraw.y} must remain strictly inside card bottom (${height})`
  );
});
