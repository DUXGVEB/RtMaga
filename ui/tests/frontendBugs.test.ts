import assert from "node:assert/strict";
import fs from "node:fs";
import { registerHooks } from "node:module";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { extractGenreStats } from "../src/lib/depthCarouselMath.ts";
import { formatSiteLabel } from "../src/lib/siteLabel.ts";
import { sanitizeTagLabel, sanitizeTagList } from "../src/lib/tagSanitizer.ts";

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

const { getDict } = await import("../src/lib/i18n.ts");

test("formatSiteLabel strips internal backend prefixes cleanly", () => {
  assert.equal(formatSiteLabel("generic:reader.example.org"), "reader.example.org");
  assert.equal(formatSiteLabel("GENERIC:comic.example.invalid"), "comic.example.invalid");
  assert.equal(formatSiteLabel("local:cbz"), "Local CBZ");
  assert.equal(formatSiteLabel("local:tachibk"), "Imported Backup");
  assert.equal(formatSiteLabel("adapter:catalog"), "catalog");
  assert.equal(formatSiteLabel("example.org"), "example.org");
  assert.equal(formatSiteLabel(null), "");
});

test("sanitizeTagLabel filters website domains, internal prefixes, and matching site names", () => {
  assert.equal(sanitizeTagLabel("generic:reader.example.org"), null);
  assert.equal(sanitizeTagLabel("reader.example.org"), null);
  assert.equal(sanitizeTagLabel("SamplePortal", "generic:sampleportal.example.org"), null);
  assert.equal(sanitizeTagLabel("Action", "generic:sampleportal.example.org"), "Action");
  assert.deepEqual(
    sanitizeTagList(
      ["Action", "generic:demo.example.org", "DemoHub", "Fantasy"],
      "generic:demohub.example.org"
    ),
    ["Action", "Fantasy"]
  );
});

test("extractGenreStats excludes website names matching item site", () => {
  const stats = extractGenreStats([
    {
      id: 1,
      title: "Alpha",
      cover: null,
      genres: ["Action", "AlphaSite", "generic:alphasite.example.org"],
      chapters: 1,
      rating: null,
      status: null,
      summary: null,
      slug: "alpha",
      site: "generic:alphasite.example.org",
      bookmarked: false,
      hasNew: false,
      isCompleted: false,
      unreadCount: 1,
      latestChapterName: null,
      resumeChapterUrl: null,
      resumeScrollRatio: 0,
      resumePageIndex: 0,
      metadataLoaded: true,
    },
  ]);
  assert.deepEqual(stats, [{ name: "Action", count: 1 }]);
});

test("English chapterCount pluralizes singular and plural correctly", () => {
  const en = getDict("en");
  assert.equal(en.chapterCount(0), "0 chapters");
  assert.equal(en.chapterCount(1), "1 chapter");
  assert.equal(en.chapterCount(2), "2 chapters");
});

test("NavFab route-close effect untracks open state and opens via click with ghost-click guard", () => {
  const navFabPath = path.resolve(
    path.dirname(fileURLToPath(import.meta.url)),
    "../src/lib/components/NavFab.svelte"
  );
  const src = fs.readFileSync(navFabPath, "utf8");

  // Root cause 1: route-change $effect must wrap `open` check in untrack(...)
  // so setting `open = true` does not immediately re-run the effect and close NavFab.
  const routeEffectMatch = src.match(
    /\/\/\s*Close menu if route changes externally[\s\S]*?\$effect\(\(\)\s*=>\s*\{([\s\S]*?)\n\s*\}\);/
  );
  assert.ok(routeEffectMatch, "expected route-change $effect in NavFab.svelte");
  assert.match(
    routeEffectMatch[1],
    /untrack\s*\(/,
    "route-change $effect must untrack `open` so opening NavFab cannot self-close"
  );

  // Root cause 2: open hit button must be clickable via onclick with CSS pointer-events: auto
  // and must not open inside onOpenPointerUp before Android WebView GestureTap click fires.
  const hitBtnMatch = src.match(/<button[\s\S]*?bind:this=\{openHitBtnEl\}[\s\S]*?\/>|<button[\s\S]*?bind:this=\{openHitBtnEl\}[\s\S]*?<\/button>/);
  assert.ok(hitBtnMatch, "expected openHitBtnEl button in NavFab.svelte");
  assert.match(hitBtnMatch[0], /onclick=\{onOpenClick\}/, "openHitBtnEl must handle onclick");
  const pointerUpMatch = src.match(/function onOpenPointerUp\([^)]*\)\s*\{([\s\S]*?)\n\s*\}/);
  assert.ok(pointerUpMatch, "expected onOpenPointerUp in NavFab.svelte");
  assert.doesNotMatch(
    pointerUpMatch[1],
    /setOpen\s*\(\s*true\s*\)/,
    "onOpenPointerUp must not call setOpen(true) before GestureTap click"
  );
  const hitCssMatch = src.match(/\.nav-morph-hit\s*\{([\s\S]*?)\}/);
  assert.ok(hitCssMatch, "expected .nav-morph-hit CSS rule");
  assert.match(
    hitCssMatch[1],
    /pointer-events:\s*auto\s*;/,
    ".nav-morph-hit must declare pointer-events: auto inside pointer-events-none stage"
  );
});

test("NavFab removes sliding white pill, switches immediately, supports left one-handed mode, and uses 15% blur", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const navFab = fs.readFileSync(path.join(uiRoot, "lib/components/NavFab.svelte"), "utf8");
  assert.doesNotMatch(navFab, /nav-morph-pill|PILL_NAV_DELAY_MS/);
  assert.match(navFab, /oneHandedMode === "left"/);
  assert.match(navFab, /class="nav-morph-glass"/);
  assert.match(navFab, /backdrop-filter:\s*blur\(var\(--nav-morph-blur,\s*3px\)\)/);

  const routerSrc = fs.readFileSync(path.join(uiRoot, "lib/stores/router.svelte.ts"), "utf8");
  assert.match(routerSrc, /returnToSettingsRoot\s*\(\)/);
  assert.match(routerSrc, /this\.commitTransition\(\{ name: "settings" \}, "back", true\)/);

  const css = fs.readFileSync(path.join(uiRoot, "app.css"), "utf8");
  assert.match(css, /--blur-15:\s*3px;/);
  assert.match(css, /\.card-empty[\s\S]*?backdrop-filter:\s*blur\(var\(--blur-15\)\)/);
  assert.match(css, /\[data-settings-surface="true"\] \.card-surface/);
  assert.match(css, /:root\[data-one-handed="left"\]/);
  assert.match(css, /:root\[data-one-handed="right"\]/);

  const androidRoot = path.resolve(uiRoot, "../../src-tauri/gen/android/app/src/main/java/com/rtmaga/reader");
  const bgClient = fs.readFileSync(path.join(androidRoot, "BgMediaWebViewClient.kt"), "utf8");
  assert.match(bgClient, /bgmedia\.localhost/);
  assert.match(bgClient, /RangeBoundedFileInputStream/);

  const deviceEnvKt = fs.readFileSync(path.join(androidRoot, "DeviceEnvPlugin.kt"), "utf8");
  assert.match(deviceEnvKt, /isMajorVideoBrand/);
  assert.match(deviceEnvKt, /val isHeic = !isExplicitVideo &&\s*!isMajorVideoBrand/);
});

test("UI recording regression guards: portals, FeedbackComposer logsLoaded, reset dialogs, NavFab, and settings card surface", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");

  const feedback = fs.readFileSync(path.join(uiRoot, "lib/components/FeedbackComposer.svelte"), "utf8");
  assert.match(feedback, /let logsLoaded = \$state\(false\)/);
  assert.match(feedback, /if \(attachLogs && !logsLoaded && !loadingLogs\)/);

  for (const rel of [
    "lib/components/SourceManagerPanel.svelte",
    "lib/components/RtmagaBackupPanel.svelte",
    "lib/components/TachibkImportModal.svelte",
    "lib/components/CbzDropZone.svelte",
  ]) {
    const src = fs.readFileSync(path.join(uiRoot, rel), "utf8");
    assert.match(src, /use:bodyPortal=/, `${rel} must portal overlays to body`);
  }

  const settings = fs.readFileSync(path.join(uiRoot, "pages/Settings.svelte"), "utf8");
  assert.match(settings, /t\.resetSectionConfirmDesc\(/);
  assert.match(settings, /t\.resetAllConfirmDesc/);

  const proxy = fs.readFileSync(path.join(uiRoot, "lib/components/ProxySettingsPanel.svelte"), "utf8");
  assert.doesNotMatch(proxy, /<h2[^>]*whitespace-nowrap/);

  const app = fs.readFileSync(path.join(uiRoot, "App.svelte"), "utf8");
  assert.match(app, /!notificationsStore\.drawerOpen/);
  assert.match(app, /!randomMangaStore\.isOpen/);

  const css = fs.readFileSync(path.join(uiRoot, "app.css"), "utf8");
  assert.match(css, /\[data-settings-surface="true"\] \.card-surface/);
  assert.match(css, /:root\[data-custom-bg="true"\] \[data-settings-surface="true"\] \.card-surface[\s\S]*?backdrop-filter:/);
});

test("SortBar route-transition effect untracks open state so opening menu does not self-close", () => {
  const sortBarPath = path.resolve(
    path.dirname(fileURLToPath(import.meta.url)),
    "../src/lib/components/SortBar.svelte"
  );
  const src = fs.readFileSync(sortBarPath, "utf8");

  assert.match(src, /import\s*\{\s*untrack\s*\}\s*from\s*["']svelte["']/, "SortBar must import untrack from svelte");

  const effectMatch = src.match(
    /\$effect\(\(\)\s*=>\s*\{\s*void\s+router\.transitionSeq;([\s\S]*?)\n\s*\}\);/
  );
  assert.ok(effectMatch, "expected router.transitionSeq $effect in SortBar.svelte");
  assert.match(
    effectMatch[1],
    /untrack\s*\(/,
    "router.transitionSeq $effect must untrack `open` so opening SortBar cannot self-close"
  );
});

test("Settings UI polish: CollapsiblePanel open/close animation, icon-only NavFab, inline SettingRow, icon-only theme/nav", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");

  const accordion = fs.readFileSync(path.join(uiRoot, "lib/components/settings/SettingAccordion.svelte"), "utf8");
  assert.match(accordion, /<CollapsiblePanel/);

  const navFab = fs.readFileSync(path.join(uiRoot, "lib/components/NavFab.svelte"), "utf8");
  assert.match(navFab, /const MENU_W = 60;/);
  assert.doesNotMatch(navFab, /<span class="truncate">/);

  const general = fs.readFileSync(path.join(uiRoot, "lib/components/settings/SettingsGeneralView.svelte"), "utf8");
  assert.match(general, /seg-btn-icon/);
  assert.doesNotMatch(general, /nav-dnd-label/);

  const row = fs.readFileSync(path.join(uiRoot, "lib/components/settings/SettingRow.svelte"), "utf8");
  assert.doesNotMatch(row, /flex-col gap-2\.5 sm:flex-row/);
});
