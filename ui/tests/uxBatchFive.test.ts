import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";

const UI_ROOT = resolve(import.meta.dirname, "..");

test("press-row never paints a white/grey rectangular background on press", () => {
  const css = readFileSync(resolve(UI_ROOT, "src/app.css"), "utf8");
  assert.doesNotMatch(
    css,
    /\.press-row:active[\s\S]*?background-color\s*:\s*var\(--accent-soft\)/
  );
  assert.doesNotMatch(
    css,
    /\.press-row\[data-pressed="true"\][\s\S]*?background-color\s*:\s*var\(--accent-soft\)/
  );
});

test("0px background blur keeps sharp wallpaper with readable scrim and no inverted text", async () => {
  const bgMod = await import("../src/lib/backgroundMedia.ts");
  assert.equal(bgMod.clampBlurPx(0), 0);
  assert.equal(bgMod.clampBlurPx(6), 6);

  const bgLayer = readFileSync(
    resolve(UI_ROOT, "src/lib/components/AppBackgroundLayer.svelte"),
    "utf8"
  );
  assert.match(bgLayer, /rgba\(10,\s*10,\s*14,\s*0\.40\)/);
  assert.match(bgLayer, /rgba\(244,\s*244,\s*247,\s*0\.46\)/);
  assert.doesNotMatch(bgLayer, /isClearBg/);

  const css = readFileSync(resolve(UI_ROOT, "src/app.css"), "utf8");
  assert.doesNotMatch(css, /data-custom-bg-clear/);
  assert.doesNotMatch(css, /mix-blend-mode\s*:\s*difference/);
});

test("FlexCard edits fields inline without bottom sheet and formats star rating cleanly", async () => {
  const typesMod = await import("../src/lib/flexcard/types.ts");
  assert.equal(typeof typesMod.splitRatingForInlineEdit, "function");
  assert.equal(typeof typesMod.formatRatingFromInlineEdit, "function");
  assert.deepEqual(typesMod.splitRatingForInlineEdit("★ 7.4"), { prefix: "★", value: "7.4" });
  assert.deepEqual(typesMod.splitRatingForInlineEdit("★ —"), { prefix: "★", value: "" });
  assert.equal(typesMod.formatRatingFromInlineEdit("★", "9.5"), "★ 9.5");
  assert.equal(typesMod.formatRatingFromInlineEdit("★", "   "), "★ —");

  const flexCard = readFileSync(resolve(UI_ROOT, "src/lib/flexcard/FlexCard.svelte"), "utf8");
  const modal = readFileSync(
    resolve(UI_ROOT, "src/lib/flexcard/FlexCardEditorModal.svelte"),
    "utf8"
  );
  assert.match(flexCard, /data-flex-field="rating"/);
  assert.match(flexCard, /data-flex-inline-input/);
  assert.match(flexCard, /flushSync/);
  assert.doesNotMatch(modal, /class="glass-sheet/);
});

test("FlexCard tilt glow is white border-only following touch coordinates with zero blue tint", async () => {
  const tiltMod = await import("../src/lib/flexcard/touchTilt.ts");
  const state = tiltMod.createTiltSpringState();
  state.currentPctX = 82;
  state.currentPctY = 18;
  state.currentGlow = 0.9;
  const css = tiltMod.getTiltCss(state);
  assert.match(css.borderBackground, /82\.0% 18\.0%/);
  assert.match(css.borderBackground, /rgba\(255,\s*255,\s*255/);
  assert.doesNotMatch(css.borderBackground, /56,\s*189,\s*248|167,\s*139,\s*250|224,\s*242,\s*254/);
  assert.doesNotMatch(css.glareBackground, /56,\s*189,\s*248/);

  const flexCard = readFileSync(resolve(UI_ROOT, "src/lib/flexcard/FlexCard.svelte"), "utf8");
  assert.doesNotMatch(flexCard, /125,\s*211,\s*252|56,\s*189,\s*248/);
  assert.match(flexCard, /mask-composite\s*:\s*exclude/);
  assert.match(flexCard, /class="border-light-line"[\s\S]*?class="border-light-spot"/);
  assert.match(flexCard, /cardGlareEl\.style\.transform\s*=\s*css\.glareTransform/);
});

test("cover tap resumes stopped chapter and title tap opens detail across Home, History, Bookmarks", async () => {
  const actionsMod = await import("../src/lib/mangaCardActions.ts");
  assert.deepEqual(
    actionsMod.resolveCoverResumeTarget({
      mangaId: 42,
      site: "example.com",
      chapterUrl: "https://example.com/ch-12",
      scrollRatio: 0.45,
      pageIndex: 7,
    }),
    {
      kind: "reader",
      mangaId: 42,
      chapterUrl: "https://example.com/ch-12",
      scrollRatio: 0.45,
      pageIndex: 7,
    }
  );
  assert.deepEqual(
    actionsMod.resolveCoverResumeTarget({
      mangaId: 42,
      site: "example.com",
      chapterUrl: null,
      scrollRatio: null,
      pageIndex: null,
    }),
    { kind: "detail", mangaId: 42 }
  );

  const gridCard = readFileSync(
    resolve(UI_ROOT, "src/lib/components/MangaGridCard.svelte"),
    "utf8"
  );
  assert.match(gridCard, /onCoverClick/);
  assert.match(gridCard, /onTitleClick/);

  const home = readFileSync(resolve(UI_ROOT, "src/pages/Home.svelte"), "utf8");
  const bookmarks = readFileSync(resolve(UI_ROOT, "src/pages/Bookmarks.svelte"), "utf8");
  const history = readFileSync(resolve(UI_ROOT, "src/pages/History.svelte"), "utf8");
  assert.match(home, /onCoverClick=/);
  assert.match(home, /onTitleClick=/);
  assert.match(bookmarks, /onCoverClick=/);
  assert.match(bookmarks, /onTitleClick=/);
  assert.match(history, /onclick=\{\(\) => void openEntry\(item\)\}[\s\S]*?aria-label=\{item\.title\}/);
});
