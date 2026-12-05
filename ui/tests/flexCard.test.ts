import assert from "node:assert/strict";
import test from "node:test";
import {
  FLEX_CARD_ASPECT_RATIOS,
  FLEX_CARD_RATIO_CONFIGS,
  buildFlexCardFilename,
  buildFlexCardOuterShadowCss,
  buildFlexCardScrimCss,
  computeCoverCropRect,
  computeFlexCardLayout,
  computeReadingPercent,
  computeTagRowLayout,
  extractDarkSurfacePaletteFromRgba,
  packMediaBinaryEnvelope,
  renderFlexCardToContext,
  resolveFlexCardRenderState,
  resolvePreviewDimensions,
  resolveStaticDimensions,
  splitGraphemes,
  truncateTextToWidth,
  wrapTextLines,
  type FlexCanvasContext,
  type FlexCardAspectRatio,
  type FlexCardComposerState,
} from "../src/lib/flexCard.ts";

function makeSampleState(overrides: Partial<FlexCardComposerState> = {}): FlexCardComposerState {
  return {
    title: "Frieren: Beyond Journey's End",
    aspectRatio: "4:3",
    shadowEnabled: true,
    selectedTags: ["Fantasy", "Adventure", "Drama", "Slice of Life", "Magic"],
    totalChapters: 125,
    chaptersRead: 90,
    personalNote: "Quietly unforgettable melancholy and warmth.",
    coverTransform: { zoom: 1, panX: 0, panY: 0 },
    ...overrides,
  };
}

function makeMockCanvasContext() {
  const renderedTexts: { text: string; x: number; y: number }[] = [];
  const shadowBlursDrawn: number[] = [];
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
      if (this.shadowBlur > 0) {
        shadowBlursDrawn.push(this.shadowBlur);
        if (clipCount === 0) {
          preClipShadowDraws += 1;
        }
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
      renderedTexts.push({ text, x, y });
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
      throw new Error("getImageData must not be invoked during Flex Card rendering");
    },
    putImageData() {
      throw new Error("putImageData must not be invoked during Flex Card rendering");
    },
  } as unknown as FlexCanvasContext;

  return {
    ctx,
    renderedTexts,
    shadowBlursDrawn,
    linearGradientsCreated,
    getPreClipShadowDraws: () => preClipShadowDraws,
    getImageDataCalls: () => getImageDataCalls,
  };
}

test("all 4 ratio groups (7 aspect ratios) obey layout directions, cover dominance, and top-right logo clearance", () => {
  assert.deepEqual(FLEX_CARD_ASPECT_RATIOS, ["4:3", "3:4", "1:1", "16:9", "9:16", "2:3", "3:2"]);

  const expectedDirection: Record<FlexCardAspectRatio, "row" | "column"> = {
    "4:3": "row",
    "3:4": "row",
    "1:1": "column",
    "16:9": "column",
    "9:16": "column",
    "2:3": "row",
    "3:2": "row",
  };

  for (const ratio of FLEX_CARD_ASPECT_RATIOS) {
    const cfg = FLEX_CARD_RATIO_CONFIGS[ratio];
    assert.equal(cfg.direction, expectedDirection[ratio], `direction mismatch for ${ratio}`);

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

    if (cfg.direction === "row") {
      assert.ok(
        layout.infoContentTopPad > layout.brandInsetTop + layout.brandPillHeight,
        `Right info column must clear top-right RtMaga logo on ${ratio}`
      );
    }

    // Vietnamese diacritic-safe line-heights
    assert.ok(layout.titleLineHeight / layout.titleFontSize >= 1.28, `title line-height on ${ratio}`);
    assert.ok(layout.commentLineHeight / layout.commentFontSize >= 1.32, `comment line-height on ${ratio}`);

    const preview = resolvePreviewDimensions(ratio, 420, 430);
    assert.ok(preview.width >= 180 && preview.height >= 180, `valid preview dims for ${ratio}`);
  }
});

test("Shadow ON reserves non-clipping outer safe padding; Shadow OFF stays flush while keeping inner scrim", () => {
  const palette = extractDarkSurfacePaletteFromRgba(null, 0, 0);

  for (const ratio of FLEX_CARD_ASPECT_RATIOS) {
    const dims = resolveStaticDimensions(ratio, "1080p");

    const withShadow = computeFlexCardLayout(dims.width, dims.height, ratio, true);
    assert.equal(withShadow.shadow.enabled, true);
    assert.ok(withShadow.shadow.padLeft > 0 && withShadow.shadow.padRight > 0);
    assert.ok(withShadow.shadow.padTop > 0 && withShadow.shadow.padBottom > 0);
    // Gaussian 3-sigma tail (1.5 * blur) + offset must fit strictly inside reserved safe padding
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
    assert.equal(flat.cardRect.x, 0);
    assert.equal(flat.cardRect.y, 0);
    assert.equal(flat.cardRect.width, dims.width);
    assert.equal(flat.cardRect.height, dims.height);
    assert.equal(buildFlexCardOuterShadowCss(flat, palette), "none");

    // Inner legibility scrim stays active even when Shadow is OFF and guarantees >= 5.5:1 on white cover
    const flatScrim = buildFlexCardScrimCss(flat, palette);
    assert.ok(flatScrim.includes("linear-gradient("), `inner scrim must stay active when Shadow OFF (${ratio})`);
    const textStartNorm =
      flat.direction === "row"
        ? (flat.infoRect.x + flat.infoContentPadX) / flat.cardRect.width
        : (flat.infoRect.y + flat.infoContentTopPad) / flat.cardRect.height;
    const [s0, s1, s2, s3] = flat.scrimStops;
    const pts: readonly [number, number][] = [
      [0, 0],
      [s0, 0],
      [s1, 0.28],
      [s2, 0.74],
      [s3, 0.96],
      [1, 1],
    ];
    let alphaAtTextStart = 1;
    for (let i = 0; i < pts.length - 1; i += 1) {
      const [x0, y0] = pts[i];
      const [x1, y1] = pts[i + 1];
      if (textStartNorm >= x0 && textStartNorm <= x1) {
        alphaAtTextStart = x1 === x0 ? y1 : y0 + ((textStartNorm - x0) / (x1 - x0)) * (y1 - y0);
        break;
      }
    }
    const blended = 15 * alphaAtTextStart + 255 * (1 - alphaAtTextStart);
    const srgb = blended / 255;
    const lin = srgb <= 0.03928 ? srgb / 12.92 : Math.pow((srgb + 0.055) / 1.055, 2.4);
    const wcagContrast = (0.955 + 0.05) / (lin + 0.05);
    assert.ok(
      wcagContrast >= 5.5,
      `Scrim contrast over white cover must be >= 5.5:1 on ${ratio}, got ${wcagContrast.toFixed(2)}:1`
    );
  }
});

test("extractDarkSurfacePaletteFromRgba keeps cohesive dark obsidian surface even on pure white cover art", () => {
  const whiteRgba = new Uint8ClampedArray(16 * 16 * 4).fill(255);
  const pal = extractDarkSurfacePaletteFromRgba(whiteRgba, 16, 16, "#f43f5e");
  assert.match(pal.surfaceHex, /^#[0-9a-f]{6}$/);
  const [r, g, b] = pal.surfaceRgb.split(",").map((s) => Number(s.trim()));
  assert.ok(r <= 44 && g <= 44 && b <= 44, `surface must remain dark obsidian, got ${pal.surfaceRgb}`);
  assert.equal(pal.accentStart, "#f43f5e");
  assert.match(pal.accentEnd, /^#[0-9a-f]{6}$/);
});

test("computeTagRowLayout caps visible tags deterministically, collapses overflow into +N, and handles ultra-long tags", () => {
  const measure = (s: string) => splitGraphemes(s).length * 7;

  // 0 tags -> omitted cleanly
  const empty = computeTagRowLayout([], 320, 10, 6, 3, measure);
  assert.deepEqual(empty.chips, []);
  assert.equal(empty.overflowCount, 0);

  // Many tags -> capped by variant max + single +N chip strictly inside row width
  const tags = ["Action", "Fantasy", "Adventure", "Drama", "Mystery", "Magic"];
  const packed = computeTagRowLayout(tags, 360, 10, 6, 3, measure);
  assert.ok(packed.visibleTags.length >= 1 && packed.visibleTags.length <= 3);
  assert.equal(packed.overflowCount, tags.length - packed.visibleTags.length);
  const lastChip = packed.chips[packed.chips.length - 1];
  assert.equal(lastChip.isOverflow, true);
  assert.equal(lastChip.label, `+${packed.overflowCount}`);
  const totalW =
    packed.chips.reduce((acc, c) => acc + c.width, 0) + Math.max(0, packed.chips.length - 1) * 6;
  assert.ok(totalW <= 360 + 1, `tag row total width ${totalW} must stay <= 360`);

  // Ultra-long single Vietnamese tag + 5 more tags -> tag 0 truncated with ellipsis + "+5" fits cleanly
  const ultraTags = [
    "Chuyển Sinh Trọng Sinh Hệ Thống Tu Tiên Đô Thị Huyền Huyễn",
    "Hành Động",
    "Phiêu Lưu",
    "Hài Hước",
    "Kỳ Ảo",
    "Lãng Mạn",
  ];
  const narrow = computeTagRowLayout(ultraTags, 210, 8, 5, 2, measure);
  assert.equal(narrow.visibleTags.length, 1);
  assert.ok(narrow.visibleTags[0].endsWith("…"));
  assert.equal(narrow.overflowCount, 5);
  assert.equal(narrow.chips[1].label, "+5");
  const narrowW = narrow.chips[0].width + 5 + narrow.chips[1].width;
  assert.ok(narrowW <= 210 + 1, `narrow ultra-long tag row ${narrowW} must stay <= 210`);
});

test("Vietnamese diacritics truncate on grapheme boundaries and progress clamps strictly to 0..100", () => {
  const viTitle = "Hệ Thống Đệ Nhất Kiếm Thần Ở Thế Giới Huyền Ảo Vô Tận Của Nhân Loại";
  const measure = (s: string) => splitGraphemes(s).length * 10;

  const lines = wrapTextLines(viTitle, 240, 2, measure);
  assert.equal(lines.length, 2);
  assert.ok(lines[1].endsWith("…"));

  const trunc = truncateTextToWidth("Đệ Nhất Kiếm Thần Ở Thế Giới", 110, measure);
  assert.ok(trunc.endsWith("…"));
  // Combined NFC characters remain intact (no orphaned combining diacritics)
  assert.equal(trunc.normalize("NFC"), trunc);

  assert.equal(computeReadingPercent(0, 0), 0);
  assert.equal(computeReadingPercent(0, 100), 0);
  assert.equal(computeReadingPercent(72, 100), 72);
  assert.equal(computeReadingPercent(100, 100), 100);
  assert.equal(computeReadingPercent(140, 100), 100);
  assert.equal(computeReadingPercent(-5, 100), 0);
});

test("renderFlexCardToContext verifies all 4 variant groups x Shadow ON/OFF x edge data with zero getImageData", () => {
  const edgeCases: { name: string; overrides: Partial<FlexCardComposerState>; cover: boolean; avatar: boolean }[] = [
    {
      name: "normal",
      overrides: { chaptersRead: 72, totalChapters: 100 },
      cover: true,
      avatar: true,
    },
    {
      name: "0pct_no_tags_empty_comment_no_cover",
      overrides: {
        title: "Đại Phụng Đả Canh Nhân — Quyển Thứ Nhất Về Kiếm Đạo Huyền Huyễn Ở Kinh Đô",
        chaptersRead: 0,
        totalChapters: 0,
        selectedTags: [],
        personalNote: "   ",
      },
      cover: false,
      avatar: false,
    },
    {
      name: "100pct_ultra_tag_long_comment_no_avatar",
      overrides: {
        chaptersRead: 200,
        totalChapters: 200,
        selectedTags: [
          "Siêu Dài Chuyển Sinh Trọng Sinh Học Đường",
          "Hành Động",
          "Kỳ Ảo",
          "Phiêu Lưu",
          "Tâm Lý",
          "Trinh Thám",
        ],
        personalNote:
          "Bộ truyện có nhịp dẫn truyện rất chắc tay, nhân vật phát triển có chiều sâu và khung hình cực kỳ mãn nhãn qua từng chương.",
      },
      cover: true,
      avatar: false,
    },
  ];

  const sampleCover = { naturalWidth: 800, naturalHeight: 1200 } as unknown as HTMLImageElement;
  const sampleAvatar = { naturalWidth: 256, naturalHeight: 256 } as unknown as HTMLImageElement;

  for (const ratio of FLEX_CARD_ASPECT_RATIOS) {
    for (const shadowEnabled of [true, false]) {
      for (const edge of edgeCases) {
        const mock = makeMockCanvasContext();
        const dims = resolveStaticDimensions(ratio, "720p");
        const resolved = resolveFlexCardRenderState(
          makeSampleState({ aspectRatio: ratio, shadowEnabled, ...edge.overrides })
        );

        renderFlexCardToContext(
          mock.ctx,
          edge.cover ? sampleCover : null,
          { resolved, width: dims.width, height: dims.height },
          edge.avatar ? sampleAvatar : null
        );

        assert.equal(mock.getImageDataCalls(), 0, "must never call CPU getImageData");

        // Pre-clip outer shadow passes drawn strictly when Shadow ON, zero when Shadow OFF
        if (shadowEnabled) {
          assert.equal(
            mock.getPreClipShadowDraws(),
            3,
            `Shadow ON must draw 3 pre-clip shadow passes (${ratio}/${edge.name})`
          );
        } else {
          assert.equal(
            mock.getPreClipShadowDraws(),
            0,
            `Shadow OFF must draw 0 outer shadow passes (${ratio}/${edge.name})`
          );
        }

        // Inner legibility scrim linear-gradient (6 stops) ALWAYS drawn even when Shadow OFF
        const hasScrim = mock.linearGradientsCreated.some((g) => g.stops.length === 6);
        assert.equal(hasScrim, true, `Inner scrim must always render (${ratio}/${edge.name})`);

        // Rule 2: RtMaga wordmark always rendered top-right
        const brandDraw = mock.renderedTexts.find((entry) => entry.text === "RtMaga");
        assert.ok(brandDraw, `RtMaga brand must render (${ratio}/${edge.name})`);

        // Rule 4: Percentage label always rendered
        const pctDraw = mock.renderedTexts.find((entry) => entry.text === `${resolved.readingPercent}%`);
        assert.ok(pctDraw, `Progress percentage must render (${ratio}/${edge.name})`);

        // Rule 6: Empty comment must omit review text; non-empty comment must render
        if (resolved.personalNote.length === 0) {
          assert.ok(
            !mock.renderedTexts.some((entry) => entry.text.includes("Quietly unforgettable")),
            `Empty comment must omit review block (${ratio}/${edge.name})`
          );
        } else {
          assert.ok(
            mock.renderedTexts.some(
              (entry) =>
                entry.text.includes("Quietly") || entry.text.includes("Bộ truyện")
            ),
            `Non-empty comment must render (${ratio}/${edge.name})`
          );
        }
      }
    }
  }
});

test("cover crop math, PNG filename builder, and binary media envelope stay deterministic", () => {
  const crop = computeCoverCropRect(1000, 1400, 400, 560, { zoom: 2, panX: 0, panY: 0 });
  assert.equal(Math.round(crop.sw), 500);
  assert.equal(Math.round(crop.sh), 700);
  assert.equal(Math.round(crop.sx), 250);
  assert.equal(Math.round(crop.sy), 350);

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
