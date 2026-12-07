import assert from "node:assert/strict";
import test from "node:test";
import {
  FLEX_CARD_ASPECT_RATIOS,
  FLEX_CARD_BLUR_PERCENT,
  FLEX_CARD_COLOR_PALETTE,
  FLEX_CARD_RATIO_CONFIGS,
  FLEX_COMMENT_MAX_CHARS,
  FLEX_REVIEWER_NAME_MAX_CHARS,
  FLEX_TAGS_MAX_LINES,
  buildFlexCardFilename,
  buildFlexCardOuterShadowCss,
  buildFlexCardScrimCss,
  buildFlexCoverFeatherMaskCss,
  computeCoverCropRect,
  computeFlexCardLayout,
  computeFlexInfoInkTheme,
  computeReadingPercent,
  computeTagLinesLayout,
  extractDarkSurfacePaletteFromRgba,
  packMediaBinaryEnvelope,
  renderFlexCardToContext,
  resolveFlexCardRenderState,
  resolvePreviewDimensions,
  resolveStaticDimensions,
  sanitizeReviewerName,
  splitGraphemes,
  truncateTextToWidth,
  wrapTextLines,
  type FlexCanvasContext,
  type FlexCardAspectRatio,
  type FlexCardComposerState,
  type FlexCardInfoBgMode,
} from "../src/lib/flexCard.ts";

function makeSampleState(overrides: Partial<FlexCardComposerState> = {}): FlexCardComposerState {
  return {
    title: "Frieren: Beyond Journey's End",
    aspectRatio: "4:3",
    shadowEnabled: true,
    infoBgMode: "blur",
    infoBgColor: FLEX_CARD_COLOR_PALETTE[0],
    selectedTags: ["Fantasy", "Adventure", "Drama", "Slice of Life", "Magic"],
    totalChapters: 125,
    chaptersRead: 90,
    personalNote: "Quietly unforgettable melancholy and warmth.",
    reviewerName: "Minh Quân",
    showReviewerName: true,
    coverTransform: { zoom: 1, panX: 0, panY: 0 },
    ...overrides,
  };
}

function makeMockCanvasContext() {
  const renderedTexts: { text: string; x: number; y: number; font: string }[] = [];
  const linearGradientsCreated: { x0: number; y0: number; x1: number; y1: number; stops: number[] }[] = [];
  let clipCount = 0;
  let preClipShadowDraws = 0;
  let getImageDataCalls = 0;

  const ctx = {
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 1,
    lineCap: "butt",
    lineJoin: "miter",
    font: "16px sans-serif",
    textAlign: "left",
    textBaseline: "alphabetic",
    shadowColor: "transparent",
    shadowBlur: 0,
    shadowOffsetX: 0,
    shadowOffsetY: 0,
    globalCompositeOperation: "source-over",
    globalAlpha: 1,
    imageSmoothingEnabled: true,
    imageSmoothingQuality: "high",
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
    clip() {
      clipCount += 1;
    },
    fill() {
      if (this.shadowBlur > 0 && clipCount === 0) {
        preClipShadowDraws += 1;
      }
    },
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
      return {
        width: splitGraphemes(text).length * size * 0.56,
        actualBoundingBoxAscent: size * 0.84,
      };
    },
    fillText(text: string, x: number, y: number) {
      renderedTexts.push({ text, x, y, font: this.font });
    },
    createLinearGradient(x0: number, y0: number, x1: number, y1: number) {
      const record = { x0, y0, x1, y1, stops: [] as number[] };
      linearGradientsCreated.push(record);
      return {
        addColorStop(offset: number) {
          record.stops.push(offset);
        },
      };
    },
    createRadialGradient() {
      return { addColorStop() {} };
    },
    getImageData() {
      getImageDataCalls += 1;
      throw new Error("getImageData must not be invoked on main output canvas");
    },
    putImageData() {
      throw new Error("putImageData must not be invoked on main output canvas");
    },
  } as unknown as FlexCanvasContext;

  return {
    ctx,
    renderedTexts,
    linearGradientsCreated,
    getPreClipShadowDraws: () => preClipShadowDraws,
    getImageDataCalls: () => getImageDataCalls,
  };
}

test("all 7 aspect ratios enforce updated orientations (3:4 & 2:3 vertical, 16:9 horizontal), cover dominance, and top-right logo clearance", () => {
  assert.deepEqual(FLEX_CARD_ASPECT_RATIOS, ["4:3", "3:4", "1:1", "16:9", "9:16", "2:3", "3:2"]);
  assert.equal(FLEX_CARD_BLUR_PERCENT, 90);
  assert.equal(FLEX_TAGS_MAX_LINES, 3);

  const expectedDirection: Record<FlexCardAspectRatio, "row" | "column"> = {
    "4:3": "row",
    "3:4": "column",
    "1:1": "column",
    "16:9": "row",
    "9:16": "column",
    "2:3": "column",
    "3:2": "row",
  };

  for (const ratio of FLEX_CARD_ASPECT_RATIOS) {
    const cfg = FLEX_CARD_RATIO_CONFIGS[ratio];
    assert.equal(cfg.direction, expectedDirection[ratio], `direction mismatch for ${ratio}`);
    assert.equal(cfg.maxTagLines, 3, `maxTagLines must be 3 for ${ratio}`);

    const dims = resolveStaticDimensions(ratio, "1080p");
    assert.equal(dims.width % 2, 0, `even export width for ${ratio}`);
    assert.equal(dims.height % 2, 0, `even export height for ${ratio}`);

    const layout = computeFlexCardLayout(dims.width, dims.height, ratio, true);
    const coverArea = layout.coverRect.width * layout.coverRect.height;
    const cardArea = layout.cardRect.width * layout.cardRect.height;
    assert.ok(
      coverArea > cardArea * 0.55,
      `Cover must dominate >55% area on ${ratio}, got ${(coverArea / cardArea).toFixed(2)}`
    );
    assert.ok(layout.infoBgBlurPx >= 14, `90% blur radius must scale cleanly on ${ratio}`);

    if (cfg.direction === "row") {
      assert.ok(
        layout.infoContentTopPad > layout.brandInsetTop + layout.brandPillHeight,
        `Right info column must clear top-right RtMaga logo on ${ratio}`
      );
    }

    assert.ok(layout.titleLineHeight / layout.titleFontSize >= 1.28, `title line-height on ${ratio}`);
    assert.ok(layout.commentLineHeight / layout.commentFontSize >= 1.30, `comment line-height on ${ratio}`);

    const preview = resolvePreviewDimensions(ratio, 400, 320);
    assert.ok(preview.width >= 150 && preview.height >= 150, `valid preview dims for ${ratio}`);
  }
});

test("Shadow ON reserves non-clipping outer padding; Shadow OFF stays flush while keeping blur/color scrim readable", () => {
  const palette = extractDarkSurfacePaletteFromRgba(null, 0, 0);

  for (const ratio of FLEX_CARD_ASPECT_RATIOS) {
    const dims = resolveStaticDimensions(ratio, "1080p");

    const withShadow = computeFlexCardLayout(dims.width, dims.height, ratio, true);
    assert.equal(withShadow.shadow.enabled, true);
    assert.ok(
      withShadow.shadow.keyBlur * 1.5 <= withShadow.shadow.padLeft + 1,
      `left shadow clipping risk on ${ratio}`
    );
    assert.ok(
      withShadow.shadow.keyOffsetY + withShadow.shadow.keyBlur * 1.5 <= withShadow.shadow.padBottom + 1,
      `bottom shadow clipping risk on ${ratio}`
    );
    assert.ok(
      withShadow.shadow.glowBlur * 1.5 <= withShadow.shadow.padTop + 1,
      `top ambient glow clipping risk on ${ratio}`
    );
    assert.notEqual(buildFlexCardOuterShadowCss(withShadow, palette), "none");

    const flat = computeFlexCardLayout(dims.width, dims.height, ratio, false);
    assert.equal(flat.shadow.enabled, false);
    assert.equal(flat.shadow.padLeft, 0);
    assert.equal(flat.shadow.padRight, 0);
    assert.equal(flat.shadow.padTop, 0);
    assert.equal(flat.shadow.padBottom, 0);
    assert.equal(flat.cardRect.width, dims.width);
    assert.equal(flat.cardRect.height, dims.height);
    assert.equal(buildFlexCardOuterShadowCss(flat, palette), "none");

    assert.ok(buildFlexCardScrimCss(flat, palette, "blur").includes("linear-gradient("));
    assert.ok(buildFlexCardScrimCss(flat, palette, "color").includes("linear-gradient("));
    assert.ok(buildFlexCoverFeatherMaskCss(flat).includes("linear-gradient("));
  }
});

test("info background modes support 90% blur and custom palette colors with adaptive WCAG ink contrast", () => {
  const darkInk = computeFlexInfoInkTheme("color", "#0f1119");
  assert.equal(darkInk.isLightSurface, false);
  assert.equal(darkInk.textPrimary, "#f8fafc");

  const lightInk = computeFlexInfoInkTheme("color", "#f1f5f9");
  assert.equal(lightInk.isLightSurface, true);
  assert.equal(lightInk.textPrimary, "#0f172a");

  // Blur mode always keeps light text over dark readability veil
  const blurInk = computeFlexInfoInkTheme("blur", "#f1f5f9");
  assert.equal(blurInk.isLightSurface, false);
  assert.equal(blurInk.textPrimary, "#f8fafc");

  const colorResolved = resolveFlexCardRenderState(
    makeSampleState({ infoBgMode: "color", infoBgColor: "#1e1b2e" })
  );
  assert.equal(colorResolved.infoBgMode, "color");
  assert.equal(colorResolved.surfacePalette.surfaceHex, "#1e1b2e");
  assert.equal(colorResolved.surfacePalette.surfaceRgb, "30, 27, 46");
});

test("computeTagLinesLayout wraps overflowing tags across up to 3 lines and collapses excess into +N", () => {
  const measure = (s: string) => splitGraphemes(s).length * 7;

  // 0 tags -> omitted
  const empty = computeTagLinesLayout([], 260, 8, 5, 3, measure);
  assert.deepEqual(empty.rows, []);
  assert.equal(empty.overflowCount, 0);

  // Moderate tag list -> wraps across 2-3 lines with zero overflow
  const mediumTags = ["Action", "Fantasy", "Adventure", "Drama", "Mystery", "Magic", "Comedy"];
  const wrapped = computeTagLinesLayout(mediumTags, 190, 8, 5, 3, measure);
  assert.ok(wrapped.rows.length >= 2 && wrapped.rows.length <= 3, `expected 2-3 rows, got ${wrapped.rows.length}`);
  assert.equal(wrapped.overflowCount, 0);
  for (const row of wrapped.rows) {
    const rowW = row.reduce((acc, c) => acc + c.width, 0) + Math.max(0, row.length - 1) * 5;
    assert.ok(rowW <= 190 + 1, `wrapped row width ${rowW} must stay <= 190`);
  }

  // Many tags -> strictly capped at 3 lines + single +N chip on line 3
  const manyTags = [
    "Action",
    "Fantasy",
    "Adventure",
    "Drama",
    "Mystery",
    "Magic",
    "Comedy",
    "Romance",
    "Historical",
    "Psychological",
    "Supernatural",
    "Sci-Fi",
    "School Life",
    "Martial Arts",
    "Slice of Life",
  ];
  const capped = computeTagLinesLayout(manyTags, 200, 8, 5, 3, measure);
  assert.equal(capped.rows.length, 3, "must cap strictly at 3 lines");
  assert.ok(capped.overflowCount > 0, "excess tags beyond 3 lines must collapse into +N");
  assert.equal(capped.visibleTags.length + capped.overflowCount, manyTags.length);
  const lastRow = capped.rows[2];
  const lastChip = lastRow[lastRow.length - 1];
  assert.equal(lastChip.isOverflow, true);
  assert.equal(lastChip.label, `+${capped.overflowCount}`);
  for (const row of capped.rows) {
    const rowW = row.reduce((acc, c) => acc + c.width, 0) + Math.max(0, row.length - 1) * 5;
    assert.ok(rowW <= 200 + 1, `capped row width ${rowW} must stay <= 200`);
  }
});

test("reviewer display name clamps strictly to 15 Vietnamese graphemes and renders in fixed bold font", () => {
  assert.equal(FLEX_REVIEWER_NAME_MAX_CHARS, 15);
  assert.equal(sanitizeReviewerName("  Đặng   Quốc Hưng  "), "Đặng Quốc Hưng");
  const over15 = sanitizeReviewerName("Nguyễn Hoàng Thiên Bảo Long");
  assert.equal(splitGraphemes(over15).length, 15);

  const hiddenWhenDisabled = resolveFlexCardRenderState(
    makeSampleState({ reviewerName: "Minh Quân", showReviewerName: false })
  );
  assert.equal(hiddenWhenDisabled.reviewerNameDisplayed, "");

  const hiddenWhenNoComment = resolveFlexCardRenderState(
    makeSampleState({ reviewerName: "Minh Quân", showReviewerName: true, personalNote: "   " })
  );
  assert.equal(hiddenWhenNoComment.reviewerNameDisplayed, "");

  const shown = resolveFlexCardRenderState(
    makeSampleState({ reviewerName: "Minh Quân", showReviewerName: true })
  );
  assert.equal(shown.reviewerNameDisplayed, "Minh Quân");

  assert.equal(FLEX_COMMENT_MAX_CHARS, 80);
  const longReview = "A".repeat(120);
  const clampedReview = resolveFlexCardRenderState(makeSampleState({ personalNote: longReview }));
  assert.equal(splitGraphemes(clampedReview.personalNote).length, 80);

  for (const ratio of FLEX_CARD_ASPECT_RATIOS) {
    const metrics = computeFlexCardLayout(1000, 1000, ratio, false);
    assert.ok(metrics.tagTopGap > metrics.sectionGap, `${ratio}: tagTopGap must shift tags lower`);
  }
});

test("Vietnamese diacritics truncate on grapheme boundaries and progress clamps strictly to 0..100", () => {
  const viTitle = "Hệ Thống Đệ Nhất Kiếm Thần Ở Thế Giới Huyền Ảo Vô Tận Của Nhân Loại";
  const measure = (s: string) => splitGraphemes(s).length * 10;

  const lines = wrapTextLines(viTitle, 240, 2, measure);
  assert.equal(lines.length, 2);
  assert.ok(lines[1].endsWith("…"));

  const trunc = truncateTextToWidth("Đệ Nhất Kiếm Thần Ở Thế Giới", 110, measure);
  assert.ok(trunc.endsWith("…"));
  assert.equal(trunc.normalize("NFC"), trunc);

  assert.equal(computeReadingPercent(0, 0), 0);
  assert.equal(computeReadingPercent(72, 100), 72);
  assert.equal(computeReadingPercent(140, 100), 100);
  assert.equal(computeReadingPercent(-5, 100), 0);
});

test("renderFlexCardToContext verifies all 7 ratios x blur/color modes x Shadow ON/OFF x reviewer name", () => {
  const sampleCover = { naturalWidth: 1200, naturalHeight: 1800 } as unknown as HTMLImageElement;
  const sampleAvatar = { naturalWidth: 256, naturalHeight: 256 } as unknown as HTMLImageElement;
  const modes: FlexCardInfoBgMode[] = ["blur", "color"];

  for (const ratio of FLEX_CARD_ASPECT_RATIOS) {
    for (const infoBgMode of modes) {
      for (const shadowEnabled of [true, false]) {
        const mock = makeMockCanvasContext();
        const dims = resolveStaticDimensions(ratio, "720p");
        const resolved = resolveFlexCardRenderState(
          makeSampleState({
            aspectRatio: ratio,
            infoBgMode,
            infoBgColor: "#1e1b2e",
            shadowEnabled,
            reviewerName: "Độc Giả RtMaga!",
            showReviewerName: true,
            selectedTags: [
              "Action",
              "Fantasy",
              "Adventure",
              "Drama",
              "Mystery",
              "Magic",
              "Comedy",
              "Romance",
              "Historical",
              "Supernatural",
            ],
          })
        );

        renderFlexCardToContext(
          mock.ctx,
          sampleCover,
          { resolved, width: dims.width, height: dims.height },
          sampleAvatar
        );

        assert.equal(mock.getImageDataCalls(), 0, "must never call getImageData on output canvas");
        assert.equal(
          mock.getPreClipShadowDraws(),
          shadowEnabled ? 3 : 0,
          `shadow pass count mismatch (${ratio}/${infoBgMode}/${shadowEnabled})`
        );

        const brandDraw = mock.renderedTexts.find((entry) => entry.text === "RtMaga");
        assert.ok(brandDraw, `RtMaga brand must render (${ratio}/${infoBgMode})`);

        const nameDraw = mock.renderedTexts.find((entry) => entry.text === "Độc Giả RtMaga!");
        assert.ok(nameDraw, `Reviewer name must render (${ratio}/${infoBgMode})`);
        assert.ok(nameDraw.font.startsWith("700 "), `Reviewer name must render in fixed bold font`);
      }
    }
  }
});

test("cover crop math, PNG filename builder, and binary media envelope stay deterministic", () => {
  const crop = computeCoverCropRect(1000, 1400, 400, 560, { zoom: 2, panX: 0, panY: 0 });
  assert.equal(Math.round(crop.sw), 500);
  assert.equal(Math.round(crop.sh), 700);

  const fileName = buildFlexCardFilename("Solo Leveling!");
  assert.equal(fileName, "rtmaga_solo_leveling_flex.png");

  const mediaEnv = packMediaBinaryEnvelope(
    fileName,
    "image/png",
    new Uint8Array([0x89, 0x50, 0x4e, 0x47])
  );
  const mdv = new DataView(mediaEnv.buffer);
  const metaLen = mdv.getUint32(0, true);
  const meta = JSON.parse(new TextDecoder().decode(mediaEnv.slice(4, 4 + metaLen)));
  assert.equal(meta.fileName, "rtmaga_solo_leveling_flex.png");
  assert.equal(meta.mimeType, "image/png");
});

test("coverPlacement 'end' mirrors coverRect, infoRect, scrims, and Canvas2D export cleanly", () => {
  const palette = extractDarkSurfacePaletteFromRgba(null, 0, 0);
  const rowEnd = computeFlexCardLayout(400, 300, "4:3", false, "end");
  assert.ok(rowEnd.coverRect.x > 0, "row 'end' places cover on right");
  assert.equal(rowEnd.infoRect.x, 0, "row 'end' places info on left");
  assert.ok(buildFlexCardScrimCss(rowEnd, palette, "blur").includes("270deg"));
  assert.ok(buildFlexCoverFeatherMaskCss(rowEnd).includes("270deg"));

  const colEnd = computeFlexCardLayout(300, 400, "3:4", false, "end");
  assert.ok(colEnd.coverRect.y > 0, "column 'end' places cover on bottom");
  assert.equal(colEnd.infoRect.y, 0, "column 'end' places info on top");
  assert.ok(buildFlexCardScrimCss(colEnd, palette, "color").includes("0deg"));
  assert.ok(buildFlexCoverFeatherMaskCss(colEnd).includes("0deg"));

  const mock = makeMockCanvasContext();
  const resolved = resolveFlexCardRenderState(makeSampleState({ coverPlacement: "end" }));
  assert.equal(resolved.coverPlacement, "end");
  renderFlexCardToContext(mock.ctx, null, { resolved, width: 400, height: 300 }, null);
  assert.ok(mock.renderedTexts.length > 0);
});
