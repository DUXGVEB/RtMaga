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

  const routeEffectMatch = src.match(
    /\$effect\(\(\)\s*=>\s*\{([\s\S]*?router\.current\.name[\s\S]*?)\n\s*\}\);/
  );
  assert.ok(routeEffectMatch, "expected route-change $effect in NavFab.svelte");
  assert.match(
    routeEffectMatch[1],
    /untrack\s*\(/,
    "route-change $effect must untrack `open` so opening NavFab cannot self-close"
  );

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

test("Settings cold-boot hydration retries until backend AppState is ready and never clobbers saved DNS", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const storeSrc = fs.readFileSync(path.join(uiRoot, "lib/stores/settings.svelte.ts"), "utf8");

  assert.match(storeSrc, /hydratedFromBackend/, "SettingsStore must track whether backend settings hydrated");
  assert.match(
    storeSrc,
    /loadInitialSettingsWithRetry/,
    "SettingsStore.init must retry api.getSettings during cold boot"
  );
  assert.doesNotMatch(
    storeSrc,
    /async init\(\)\s*\{[\s\S]{0,220}this\.applyAppearance\(this\.value\)/,
    "SettingsStore.init must not overwrite bootAppearance cache with DEFAULT_SETTINGS before getSettings resolves"
  );

  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");
  const libRs = fs.readFileSync(path.join(rustRoot, "lib.rs"), "utf8");
  assert.match(
    libRs,
    /app\.manage\([\s\S]{0,250}settings:\/\/changed/,
    "setup_app must emit settings://changed after managing AppState"
  );

  const stateRs = fs.readFileSync(path.join(rustRoot, "state.rs"), "utf8");
  assert.match(
    stateRs,
    /rebuild_url_manga_client/,
    "AppState must rebuild url_manga_client when DNS or proxy settings change"
  );

  const extRs = fs.readFileSync(path.join(rustRoot, "services/url_extension.rs"), "utf8");
  assert.match(
    extRs,
    /build_doh_resolver/,
    "url_extension HTTP client must wire DoH resolver from settings"
  );
});

test("Multi-chapter continuous reading avoids dual-pipeline races, WebView permit starvation, and scroll retry storms", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const reader = fs.readFileSync(path.join(uiRoot, "pages/Reader.svelte"), "utf8");
  const appendFn = reader.match(/async function appendNextChapter[\s\S]*?\n  \}\n/);
  assert.ok(appendFn, "expected appendNextChapter in Reader.svelte");
  assert.doesNotMatch(
    appendFn[0],
    /startChapterExtraction/,
    "appendNextChapter must not launch duplicate extraction_jobs alongside getOfflineChapter"
  );
  assert.match(appendFn[0], /appendRetryCooldownUntil/, "appendNextChapter must guard scroll retries with cooldown");
  assert.match(appendFn[0], /fetchFailureStore\.handleFetchError/, "appendNextChapter must route FetchFailure errors");

  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");
  const jobsRs = fs.readFileSync(path.join(rustRoot, "services/extraction_jobs.rs"), "utf8");
  assert.match(jobsRs, /count_existing_chapter_pages/, "extraction_jobs must skip already-cached chapters");
  assert.match(jobsRs, /cancel_prefetch_jobs_for_manga/, "extraction_jobs must cancel manga prefetches on foreground/exit");

  const androidWvRs = fs.readFileSync(path.join(rustRoot, "android_webview.rs"), "utf8");
  assert.match(
    androidWvRs,
    /cancel\.cancelled\(\)[\s\S]{0,180}cancel_canvas_job/,
    "AndroidPipelineWebView::render_and_collect must abort Layer4 WebView on cancellation"
  );

  const pluginKt = fs.readFileSync(
    path.resolve(uiRoot, "../../src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/OffscreenWebViewPlugin.kt"),
    "utf8"
  );
  assert.match(pluginKt, /pooledOffscreenUseCount\s*>=\s*3/, "pooledOffscreenWebView must recycle periodically");
  assert.match(pluginKt, /awaitCleanup\s*=\s*true/, "releaseManagedOffscreenWebView must await cleanup before permit release");
  assert.match(pluginKt, /activeLayer4Cancel\.set\(true\)/, "webOpen must preempt background Layer4 on permit contention");

  const urlMangaCore = fs.readFileSync(
    path.resolve(uiRoot, "../../crates/mangacore/src/url_manga/mod.rs"),
    "utf8"
  );
  assert.match(urlMangaCore, /pool_idle_timeout/, "url_manga reqwest client must bound pool_idle_timeout");
  assert.match(urlMangaCore, /pool_max_idle_per_host/, "url_manga reqwest client must bound pool_max_idle_per_host");
});

test("Reader smoothness optimizations eliminate O(N) scroll scans, blocking image I/O, GPU layer bloat, and redundant IPC", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const reader = fs.readFileSync(path.join(uiRoot, "pages/Reader.svelte"), "utf8");

  const focusFn = reader.match(/function readVerticalFocusSnapshot[\s\S]*?\n  \}\n/);
  assert.ok(focusFn, "expected readVerticalFocusSnapshot in Reader.svelte");
  assert.doesNotMatch(
    focusFn[0],
    /querySelectorAll<HTMLElement>\("\[data-page-key\]"\)/,
    "readVerticalFocusSnapshot must not scan every [data-page-key] across all chapters on scroll"
  );
  assert.doesNotMatch(
    focusFn[0],
    /closest<HTMLElement>\("\[data-chapter-url\]"\)/,
    "readVerticalFocusSnapshot must not call closest([data-chapter-url]) per page"
  );
  assert.match(
    reader,
    /collectSectionPagesForFocus/,
    "Reader must binary-search pages inside near-viewport chapter sections"
  );
  assert.match(
    reader,
    /prefetched\.set\(normNext,\s*chap\)/,
    "Reader must populate the prefetched chapter map ahead of appendNextChapter"
  );
  assert.match(
    reader,
    /const verticalZoomActive = \$derived\([\s\S]*?\?\s*`transform:[\s\S]*?:\s*""/,
    "verticalZoomStyle must emit empty string when unzoomed to avoid giant GPU compositing layer"
  );
  assert.doesNotMatch(reader, /\bfocusedKeys\b/, "dead focusedKeys reactive state must be removed");
  assert.match(
    reader,
    /ratio >= 0\.95 && !reportedFinishedChapterUrls\.has\(norm\)/,
    "scheduleSaveProgress must only send reportReaderScrollRatio once at >= 0.95"
  );
  assert.match(
    reader,
    /data-chrome-hidden=\{!showChrome/,
    "hidden Reader top chrome must mark data-chrome-hidden to disable backdrop blur"
  );
  assert.match(
    reader,
    /data-chrome-hidden=\{!toolbarVisible/,
    "hidden Reader bottom chrome must mark data-chrome-hidden to disable backdrop blur"
  );

  const pageImage = fs.readFileSync(path.join(uiRoot, "lib/components/PageImage.svelte"), "utf8");
  assert.doesNotMatch(pageImage, /imgEl\.src\s*=\s*""/, "abortInFlightImage must not assign empty string src");
  assert.match(pageImage, /img\.decode\(\)/, "PageImage must decode images asynchronously before reveal");
  assert.doesNotMatch(pageImage, /backface-visibility:\s*hidden/, "PageImage <img> must not force per-page GPU layers");

  const appCss = fs.readFileSync(path.join(uiRoot, "app.css"), "utf8");
  assert.match(
    appCss,
    /\.reader-page-contain\s*\{\s*contain:\s*layout style paint;/,
    ".reader-page-contain must include paint containment"
  );
  assert.match(
    appCss,
    /\.reader-chrome-spring\[data-chrome-hidden="true"\]/,
    "hidden reader chrome must disable backdrop-filter"
  );

  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");
  const urlMangaService = fs.readFileSync(path.join(rustRoot, "services/url_manga.rs"), "utf8");
  assert.match(
    urlMangaService,
    /pub\(crate\) async fn read_offline_image/,
    "read_offline_image must be async to avoid blocking Tokio workers"
  );
  assert.match(
    urlMangaService,
    /tokio::task::spawn_blocking/,
    "read_offline_image must offload std::fs I/O to spawn_blocking"
  );
  assert.match(
    urlMangaService,
    /OFFLINE_ROOT_CANON_CACHE/,
    "read_offline_image must cache canonicalized offline root"
  );

  const imageProxy = fs.readFileSync(path.join(rustRoot, "image_proxy.rs"), "utf8");
  assert.match(
    imageProxy,
    /ResponseCachePolicy::OfflinePage\s*=>\s*"private, max-age=300"/,
    "offline manga pages must use short-lived private WebView caching"
  );
});

test("Web-read manga open detail page without cover, show paused-at link and Continue Reading, and stay deletable", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const home = fs.readFileSync(path.join(uiRoot, "pages/Home.svelte"), "utf8");
  const bookmarks = fs.readFileSync(path.join(uiRoot, "pages/Bookmarks.svelte"), "utf8");
  const mangaPage = fs.readFileSync(path.join(uiRoot, "pages/Manga.svelte"), "utf8");

  assert.doesNotMatch(
    home,
    /maybeOpenInWebViewMode/,
    "Home.svelte must open Manga detail page instead of hijacking taps straight into WebView"
  );
  assert.doesNotMatch(
    bookmarks,
    /maybeOpenInWebViewMode/,
    "Bookmarks.svelte must open Manga detail page instead of hijacking taps straight into WebView"
  );
  assert.match(
    mangaPage,
    /const isWebViewManga = \$derived\(/,
    "Manga.svelte must detect web-read manga entries"
  );
  assert.match(
    mangaPage,
    /\{#if !isWebViewManga\}[\s\S]{0,400}data-hero-cover-target/,
    "Manga.svelte must hide cover box for web-read manga"
  );
  assert.match(
    mangaPage,
    /t\.webPausedAtLabel[\s\S]{0,1200}pausedAtUrl/,
    "Manga.svelte must show the paused-at link for web-read manga"
  );
  assert.match(
    mangaPage,
    /openWebViewReaderNow\(targetUrl,[\s\S]{0,600}api\.getManga\(manga\.id\)/,
    "Manga.svelte Continue Reading must open WebView at pausedAtUrl and refresh paused link on return"
  );
  assert.match(
    mangaPage,
    /showDeleteModal = true/,
    "Manga.svelte must keep permanent delete action accessible for web-read manga"
  );

  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");
  const repoManga = fs.readFileSync(path.join(rustRoot, "repo/manga.rs"), "utf8");
  assert.match(
    repoManga,
    /canonical_host[\s\S]{0,300}should_rename/,
    "record_webview_chapter_visit must upgrade host/path placeholder chapter names to real page titles"
  );
});

test("FlexCard keeps 3D tilt compositor-only, restores hidden sections, copies reliably, and renders crisp PNGs", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const card = fs.readFileSync(path.join(uiRoot, "lib/flexcard/FlexCard.svelte"), "utf8");
  const modal = fs.readFileSync(path.join(uiRoot, "lib/flexcard/FlexCardEditorModal.svelte"), "utf8");
  const png = fs.readFileSync(path.join(uiRoot, "lib/flexcard/renderFlexCardPng.ts"), "utf8");
  const mangaPage = fs.readFileSync(path.join(uiRoot, "pages/Manga.svelte"), "utf8");

  assert.doesNotMatch(
    card,
    /tiltShellEl\.style\.boxShadow\s*=/,
    "applyTiltDom must never mutate boxShadow per animation frame"
  );
  assert.doesNotMatch(
    card,
    /cardGlareEl\.style\.background\s*=/,
    "applyTiltDom must animate glare via GPU transform instead of radial-gradient repaint"
  );
  assert.match(
    card,
    /cardGlareEl\.style\.transform\s*=\s*css\.glareTransform/,
    "FlexCard glare must animate via compositor glareTransform"
  );
  assert.doesNotMatch(
    card,
    /backdrop-filter:\s*blur\(30px\)/,
    "FlexCard panel must not run a redundant 30px backdrop-filter blur inside 3D tilt"
  );
  assert.doesNotMatch(
    card,
    /transform-style:\s*preserve-3d/,
    "FlexCard tilt-shell must stay flat so Skia caches the card texture during 3D tilt"
  );
  assert.doesNotMatch(
    card,
    /filter:\s*blur\(22px\)/,
    "FlexCard bg must downscale blur target instead of running full-res 22px blur"
  );
  assert.doesNotMatch(
    card,
    /decoding="sync"/,
    "FlexCard images must decode asynchronously"
  );
  assert.match(
    card,
    /cachedHitRect/,
    "FlexCard must cache hit-area rect on pointerdown/tilt start instead of measuring on every pointermove"
  );
  assert.match(
    card,
    /if\s*\(layoutEditMode\s*&&\s*spot\s*!==\s*"cover"\)\s*return;/,
    "Tapping non-cover spots in layout edit mode must not open the text bottom sheet"
  );
  assert.match(
    card,
    /\.prog\s*\{[\s\S]{0,160}height:\s*4cqw/,
    "Progress hotspot must keep an enlarged touch target"
  );
  assert.match(
    card,
    /addEventListener\("mousedown",\s*onHitMouseDown\)/,
    "FlexCard must intercept synthesized mousedown on active inline field labels so Android WebView does not steal focus and flash-close the keyboard"
  );
  assert.match(
    card,
    /function\s+handleInlineBlur\s*\(/,
    "FlexCard inline inputs must guard blur against focus moving inside the same active field"
  );
  assert.match(
    card,
    /data-flex-field="chapters"[\s\S]{0,220}tabindex=\{interactive && editingField !== "chapters" \? 0 : undefined\}/,
    "Active stat field wrapper must drop tabindex while editing so tapping its label cannot steal focus"
  );

  assert.match(
    modal,
    /SlidersHorizontal/,
    "FlexCard modal must expose a dedicated Layout & Elements toggle in the action bar"
  );
  assert.match(
    modal,
    /visibility\s*=\s*createDefaultFlexCardVisibility\(\)/,
    "FlexCard modal must reset visibility on open and on Reset"
  );
  assert.match(
    modal,
    /visibilityItems[\s\S]{0,600}aria-pressed=\{visibility\[item\.key\]\}/,
    "Layout edit panel must let users restore every hidden section"
  );
  assert.match(
    modal,
    /copyViaTextarea/,
    "Share link must include a textarea execCommand fallback for Android WebView"
  );
  assert.match(
    modal,
    /var\(--ime-bottom\)/,
    "FlexCard editor sheet must respect Android IME bottom inset"
  );
  assert.match(
    modal,
    /bind:editingField[\s\S]{0,200}onDataChange/,
    "FlexCard modal must wire direct inline editing instead of a separate bottom sheet"
  );
  assert.match(
    modal,
    /\.flexcard-modal-dialog\s*\{[\s\S]{0,220}overflow-x:\s*hidden;[\s\S]{0,220}overscroll-behavior:\s*none;[\s\S]{0,220}scrollbar-width:\s*none;/,
    "FlexCard modal dialog must hide horizontal tilt scrollbar and disable Android WebView overscroll stretch distortion"
  );
  assert.match(
    mangaPage,
    /router\.leaveRemovedManga\(targetId\)/,
    "Hiding a manga must leave via leaveRemovedManga so stale Reader routes on the back stack never auto-open"
  );
  const routerSrc = fs.readFileSync(path.join(uiRoot, "lib/stores/router.svelte.ts"), "utf8");
  const readerPage = fs.readFileSync(path.join(uiRoot, "pages/Reader.svelte"), "utf8");
  const appSrc = fs.readFileSync(path.join(uiRoot, "App.svelte"), "utf8");
  assert.match(
    routerSrc,
    /leaveRemovedManga\s*\(\s*mangaId:\s*number\s*\)/,
    "Router must expose leaveRemovedManga to strip reader and removed manga entries from back stack"
  );
  assert.match(
    readerPage,
    /router\.goManga\(mangaId,\s*true\)/,
    "Exiting Reader to Manga detail must replace the Reader route instead of pushing Reader onto back stack"
  );
  assert.match(
    appSrc,
    /router\.goManga\(res\.manga\.id,\s*router\.current\.name === "reader"\)/,
    "Opening a shared URL while reading must replace the active Reader route"
  );

  assert.match(
    png,
    /truncateWithEllipsis\(ctx,\s*data\.url\.replace/,
    "PNG export must ellipsize long URLs instead of horizontally squishing text"
  );
  assert.match(
    png,
    /const descAnchorY = showStats \? statsY : footY;/,
    "PNG export must still draw description when stats are hidden"
  );
  assert.match(
    png,
    /moreCount\s*>\s*0[\s\S]{0,100}`\+\$\{moreCount\}`/,
    "PNG export must render +N overflow tag chip matching live FlexCard"
  );
  assert.match(
    png,
    /const btnW = Math\.max\(12 \* cqw,\s*btnTextW \+ 4\.8 \* cqw\)/,
    "PNG export CTA pill must dynamically fit localized Read Now text"
  );

  assert.doesNotMatch(
    mangaPage,
    /isCompleted \? "Hoàn thành" : "Đang tiến hành"/,
    "Manga.svelte flexCardInitialData must use localized status instead of hardcoded Vietnamese"
  );
});

test("Rtmaga backup import avoids lag storms, handles duplicate imports and URL conflicts, and preserves ratings", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");
  const androidRoot = path.resolve(
    uiRoot,
    "../../src-tauri/gen/android/app/src/main/java/com/rtmaga/reader"
  );

  const backupRs = fs.readFileSync(path.join(rustRoot, "services/backup_service.rs"), "utf8");
  assert.match(backupRs, /IMPORT_BG_GEN/, "backup import must cancel superseded background tasks");
  assert.match(backupRs, /ensure_sources_for_backup_urls/, "backup import must batch source discovery");
  assert.match(backupRs, /spawn_throttled_cover_hydration/, "backup import must throttle cover hydration");
  assert.match(backupRs, /norm_canonical_url_key/, "backup import must normalize www/case/trailing-slash URLs");
  assert.match(backupRs, /RTRIM\(base_url, '\/'\)/, "backup import must resolve saved_source base_url collisions");
  assert.match(backupRs, /external_ratings_json/, "backup must export and restore external ratings");
  assert.match(backupRs, /ensure_history_chapter_row/, "backup import must materialize history pointer chapter rows");
  assert.match(backupRs, /clear_all_chapter_pages/, "overwrite import must purge transient page cache");

  const sourcesRs = fs.readFileSync(path.join(rustRoot, "services/sources.rs"), "utf8");
  assert.match(sourcesRs, /AUTO_SOURCE_SEM/, "auto-source discovery must throttle concurrency");
  assert.match(sourcesRs, /AUTO_SOURCE_IN_FLIGHT/, "auto-source discovery must deduplicate in-flight hosts");

  const imageCacheRs = fs.readFileSync(path.join(rustRoot, "cache/image.rs"), "utf8");
  assert.match(imageCacheRs, /spawn_throttled_cover_hydration/);
  assert.doesNotMatch(
    imageCacheRs,
    /file\.sync_all\(\)\.await/,
    "image cache writes must avoid per-file fsync stalls on Android flash"
  );

  const coverCacheTs = fs.readFileSync(path.join(uiRoot, "lib/stores/coverCache.svelte.ts"), "utf8");
  assert.match(coverCacheTs, /PREFETCH_CONCURRENCY\s*=\s*2/);
  assert.match(coverCacheTs, /MAX_PREFETCH_QUEUE\s*=\s*24/);

  const backupPanel = fs.readFileSync(
    path.join(uiRoot, "lib/components/RtmagaBackupPanel.svelte"),
    "utf8"
  );
  assert.match(backupPanel, /kind === "corrupted_data"/);

  const mainActivityKt = fs.readFileSync(path.join(androidRoot, "MainActivity.kt"), "utf8");
  assert.match(mainActivityKt, /pendingSafOpenCallback/);
  assert.match(mainActivityKt, /pendingSafCreateCallback/);
});

test("Reader auto-cleans transient chapter image cache on chapter transition, exit, and startup while keeping covers", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");
  const androidRoot = path.resolve(
    uiRoot,
    "../../src-tauri/gen/android/app/src/main/java/com/rtmaga/reader"
  );

  const commandsRs = fs.readFileSync(path.join(rustRoot, "commands.rs"), "utf8");
  assert.match(
    commandsRs,
    /purge_chapter_page_cache[\s\S]{0,450}clear_offline_chapter_for_manga/,
    "purge_chapter_page_cache must clean offline chapter dir"
  );
  assert.match(
    commandsRs,
    /purge_manga_page_cache[\s\S]{0,500}cancel_prefetch_jobs_for_manga[\s\S]{0,300}clear_offline_chapters_for_manga/,
    "purge_manga_page_cache must cancel prefetch jobs and clean all offline chapter dirs"
  );

  const urlMangaRs = fs.readFileSync(path.join(rustRoot, "services/url_manga.rs"), "utf8");
  assert.match(urlMangaRs, /pub\(crate\) async fn clear_offline_chapter_for_manga/);
  assert.match(urlMangaRs, /pub\(crate\) async fn purge_all_transient_offline_chapters/);
  assert.match(urlMangaRs, /state\s*\.images\s*\.put_cover\(/, "covers must persist into app data cover storage");

  const libRs = fs.readFileSync(path.join(rustRoot, "lib.rs"), "utf8");
  const purgeCalls = libRs.match(/purge_all_transient_offline_chapters/g) ?? [];
  assert.ok(purgeCalls.length >= 2, "lib.rs must sweep offline chapter cache on startup and exit");

  const cleanupKt = fs.readFileSync(path.join(androidRoot, "TaskRemovedCleanupService.kt"), "utf8");
  assert.match(cleanupKt, /context\.dataDir/);
  assert.match(cleanupKt, /"offline_manga"/);
  assert.match(cleanupKt, /"cache\/extract_tmp"/);
  assert.match(cleanupKt, /child\.isDirectory/);

  const reader = fs.readFileSync(path.join(uiRoot, "pages/Reader.svelte"), "utf8");
  assert.match(reader, /await\s+api\.purgeMangaPageCache\(mangaId\)/);
});

test("Settings Storage cleanup engine targets manga and sources without manual chapter cache controls and restores deleted source on read", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");

  const storageView = fs.readFileSync(
    path.join(uiRoot, "lib/components/settings/SettingsStorageView.svelte"),
    "utf8"
  );
  assert.match(storageView, /onClearAllManga/);
  assert.match(storageView, /onClearAllSources/);
  assert.doesNotMatch(storageView, /clearPageCacheBtn/);
  assert.doesNotMatch(storageView, /maxCacheLabel/);

  const settingsPage = fs.readFileSync(path.join(uiRoot, "pages/Settings.svelte"), "utf8");
  assert.match(settingsPage, /api\.listStorageManga\(/);
  assert.match(settingsPage, /api\.listStorageSources\(/);
  assert.match(settingsPage, /api\.clearAllLibraryManga\(/);
  assert.match(settingsPage, /api\.clearAllSavedSources\(/);

  const libraryRs = fs.readFileSync(path.join(rustRoot, "services/library.rs"), "utf8");
  const clearSourcesFn = libraryRs.match(
    /pub\(crate\) async fn clear_all_saved_sources[\s\S]*?\n\}/
  );
  assert.ok(clearSourcesFn, "expected clear_all_saved_sources in library.rs");
  assert.match(clearSourcesFn[0], /DELETE FROM saved_source/);
  assert.doesNotMatch(
    clearSourcesFn[0],
    /DELETE FROM manga/,
    "cleaning sources must keep all manga rows intact"
  );

  const urlMangaRs = fs.readFileSync(path.join(rustRoot, "services/url_manga.rs"), "utf8");
  assert.match(
    urlMangaRs,
    /if !cache_only[\s\S]{0,250}ensure_source_for_url_manga/,
    "opening a chapter to read must auto-restore deleted source"
  );

  const reader = fs.readFileSync(path.join(uiRoot, "pages/Reader.svelte"), "utf8");
  assert.match(reader, /libraryCache\.invalidateSources\(\)/);
});

test("RandomMangaModal reserves fixed heights for chips, title, meta, tags, and description to prevent layout bounce", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const modal = fs.readFileSync(
    path.join(uiRoot, "lib/components/RandomMangaModal.svelte"),
    "utf8"
  );
  assert.match(modal, /h-\[44px\][\s\S]{0,60}leading-\[22px\]/, "title must reserve fixed 2-line height");
  assert.match(modal, /h-\[38px\][\s\S]{0,60}leading-\[19px\]/, "summary must reserve fixed 2-line height");
  assert.doesNotMatch(
    modal,
    /\{#if displayTags\.visible\.length > 0\}\s*<div class="mt-2/,
    "tags row container must stay mounted to prevent vertical bounce"
  );
  assert.doesNotMatch(
    modal,
    /\{#if activeItem\.summary\}\s*<p class="mt-2/,
    "summary paragraph container must stay mounted to prevent vertical bounce"
  );
});

test("Background media picker prefers Android Photo Picker PickVisualMedia with SAF fallback to avoid MIUI Bundle NPE", () => {
  const androidRoot = path.resolve(
    path.dirname(fileURLToPath(import.meta.url)),
    "../../src-tauri/gen/android/app/src/main/java/com/rtmaga/reader"
  );
  const mainKt = fs.readFileSync(path.join(androidRoot, "MainActivity.kt"), "utf8");
  assert.match(mainKt, /ActivityResultContracts\.PickVisualMedia\(\)/, "MainActivity must register PickVisualMedia launcher");
  assert.match(mainKt, /fun launchVisualMediaPicker\(/, "MainActivity must expose launchVisualMediaPicker");
  assert.match(mainKt, /visualMediaPausedForPicker/, "MainActivity must recover dropped visual media picker callbacks");

  const envKt = fs.readFileSync(path.join(androidRoot, "DeviceEnvPlugin.kt"), "utf8");
  assert.match(
    envKt,
    /ActivityResultContracts\.PickVisualMedia\.isPhotoPickerAvailable\(/,
    "DeviceEnvPlugin must check PickVisualMedia availability before falling back to ACTION_OPEN_DOCUMENT"
  );
  assert.match(
    envKt,
    /PickVisualMediaRequest\([\s\S]{0,80}ImageAndVideo/,
    "DeviceEnvPlugin must request ImageAndVideo via PickVisualMediaRequest"
  );
  assert.match(envKt, /launchVisualMediaPicker\(/, "DeviceEnvPlugin must launch MainActivity visual media picker");
  assert.match(envKt, /launchSafOpenDocument\(/, "DeviceEnvPlugin must preserve SAF fallback");
});

test("FlexCard inline editor fixes desc/rating CSS specificity, IME Enter, docked customize panel, and QR edit preservation", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const card = fs.readFileSync(path.join(uiRoot, "lib/flexcard/FlexCard.svelte"), "utf8");
  const modal = fs.readFileSync(
    path.join(uiRoot, "lib/flexcard/FlexCardEditorModal.svelte"),
    "utf8"
  );
  const mangaPage = fs.readFileSync(path.join(uiRoot, "pages/Manga.svelte"), "utf8");

  assert.match(
    card,
    /textarea\.inline-textarea\.desc-text-edit\s*\{[\s\S]{0,160}font-size:\s*2\.65cqw/,
    "Description textarea must keep 2.65cqw specificity above .inline-textarea font: inherit"
  );
  assert.match(
    card,
    /\.stats \.stat-rating b\.inline-rating-row\s*\{[\s\S]{0,160}display:\s*inline-flex/,
    "Rating inline row must keep inline-flex above .stats b display: block"
  );
  assert.match(
    card,
    /\.stats \.stat-rating b\.inline-rating-row > span\.inline-rating-star\s*\{[\s\S]{0,160}display:\s*inline/,
    "Rating star prefix must stay inline and inherit color instead of .stats span style"
  );
  assert.match(
    card,
    /e\.isComposing \|\| e\.keyCode === 229/,
    "FlexCard inline Enter commit must guard against IME composition"
  );
  assert.match(
    card,
    /tags:\s*normalizeFlexCardTags\(\[draftTags\]\)/,
    "FlexCard inline tags commit must normalize separators and duplicates"
  );
  assert.match(
    modal,
    /class="flexcard-settings-dock w-full"/,
    "FlexCard layout customize panel must dock below the card instead of overlapping it"
  );
  assert.doesNotMatch(
    modal,
    /bottom-full[\s\S]{0,80}flexcard-settings/,
    "FlexCard customize panel must never float over the bottom half of the card"
  );
  assert.match(
    modal,
    /onclick=\{finishInlineEdit\}/,
    "FlexCard modal must expose an explicit Done bar while editing inline fields"
  );
  assert.match(
    mangaPage,
    /<GlassDialog[\s\S]{0,40}open=\{qrOpen\}[\s\S]{0,40}zIndex=\{90\}/,
    "QR dialog must stack above FlexCard modal without closing FlexCard or discarding edits"
  );
});

test("Search page searches manga titles directly across saved sources with IME guard and backend cancel", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");
  const searchPage = fs.readFileSync(path.join(uiRoot, "pages/Search.svelte"), "utf8");
  const apiTs = fs.readFileSync(path.join(uiRoot, "lib/api.ts"), "utf8");
  const sourcesRs = fs.readFileSync(path.join(rustRoot, "services/sources.rs"), "utf8");
  const commandsRs = fs.readFileSync(path.join(rustRoot, "commands.rs"), "utf8");
  const libRs = fs.readFileSync(path.join(rustRoot, "lib.rs"), "utf8");

  assert.match(searchPage, /api\.searchSavedSourcesStream\(/);
  assert.match(searchPage, /api\.cancelSavedSourcesSearch\(/);
  assert.match(searchPage, /api\.browseSavedSource\(/);
  assert.match(searchPage, /oncompositionstart=/);
  assert.match(searchPage, /registerPendingManga\(/);
  assert.doesNotMatch(
    searchPage,
    /discoverMangaUrlsStream/,
    "Search page must search saved sources directly instead of running URL auto-discovery"
  );
  assert.match(apiTs, /cancelSavedSourcesSearch:/);
  assert.match(sourcesRs, /pub\(crate\) fn cancel_saved_sources_search/);
  assert.match(sourcesRs, /matches!\(kind,\s*CmsKind::BrowserOnly \| CmsKind::Unknown\)/);
  assert.match(commandsRs, /pub\(crate\) fn cancel_saved_sources_search/);
  assert.match(libRs, /commands::cancel_saved_sources_search/);
});

test("Multi-source All search avoids self-cancel IPC race and includes REST v5 fallback parity", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const rustRoot = path.resolve(uiRoot, "../../src-tauri/src");
  const searchPage = fs.readFileSync(path.join(uiRoot, "pages/Search.svelte"), "utf8");
  const sourcesRs = fs.readFileSync(path.join(rustRoot, "services/sources.rs"), "utf8");

  assert.match(
    searchPage,
    /async function runSavedSourceSearch[\s\S]{0,160}cancelActiveWork\(sourceId !== null\)/,
    "Starting a new All search must not fire an un-awaited cancel IPC that races and kills the new stream"
  );
  const searchSingleMatch = sourcesRs.match(
    /async fn search_single_source[\s\S]*?^\}/m
  );
  assert.ok(searchSingleMatch, "expected search_single_source in sources.rs");
  assert.match(
    searchSingleMatch[0],
    /try_rest_manga_v5_catalog_fallback/,
    "search_single_source must include REST v5 catalog fallback matching browse_saved_source"
  );
  const searchAcrossMatch = sourcesRs.match(
    /async fn search_across_sources_inner[\s\S]*?^\}/m
  );
  assert.ok(searchAcrossMatch, "expected search_across_sources_inner in sources.rs");
  assert.match(
    searchAcrossMatch[0],
    /Err\(AppError::Cancelled\s*\{\s*code:\s*"cancelled"\s*\}\)/,
    "Superseded multi-source search must return AppError::Cancelled instead of an empty success payload"
  );
});

test("Overlays lock background scroll, respect IME, prevent sheet-drag hijacks, and keep Settings subscreen header sticky", () => {
  const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
  const androidManifest = fs.readFileSync(
    path.resolve(uiRoot, "../../src-tauri/gen/android/app/src/main/AndroidManifest.xml"),
    "utf8"
  );
  const portalTs = fs.readFileSync(path.join(uiRoot, "lib/portal.ts"), "utf8");
  const navFab = fs.readFileSync(path.join(uiRoot, "lib/components/NavFab.svelte"), "utf8");
  const sortBar = fs.readFileSync(path.join(uiRoot, "lib/components/SortBar.svelte"), "utf8");
  const glassDialog = fs.readFileSync(path.join(uiRoot, "lib/components/GlassDialog.svelte"), "utf8");
  const glassSheet = fs.readFileSync(path.join(uiRoot, "lib/components/GlassSheet.svelte"), "utf8");
  const randomModal = fs.readFileSync(
    path.join(uiRoot, "lib/components/RandomMangaModal.svelte"),
    "utf8"
  );
  const stackDeck = fs.readFileSync(path.join(uiRoot, "lib/components/StackDeck.svelte"), "utf8");
  const settingsPage = fs.readFileSync(path.join(uiRoot, "pages/Settings.svelte"), "utf8");
  const touchGuard = fs.readFileSync(path.join(uiRoot, "lib/touchGuard.ts"), "utf8");

  assert.match(portalTs, /export function acquireBodyScrollLock/);
  assert.match(portalTs, /main\.style\.touchAction = "none"/);
  assert.match(navFab, /acquireBodyScrollLock/);
  assert.match(navFab, /touch-action:\s*none;/);
  assert.match(sortBar, /acquireBodyScrollLock/);
  assert.match(sortBar, /touch-action:\s*none;/);
  assert.match(glassDialog, /var\(--ime-bottom\)/);
  assert.match(glassDialog, /touch-action:\s*none;/);
  assert.match(glassSheet, /\[data-no-sheet-drag\],\s*\.glass-menu/);
  assert.match(glassSheet, /var\(--ime-bottom\)/);
  assert.match(randomModal, /data-no-sheet-drag[\s\S]{0,160}class="glass-menu/);
  assert.match(stackDeck, /data-no-sheet-drag/);
  assert.match(stackDeck, /style="touch-action: none;"/);
  assert.match(settingsPage, /settings-sub-header app-header-bar sticky top-0/);
  assert.match(settingsPage, /subscreen-scroll-area/);
  assert.match(touchGuard, /blurActiveTextInput/);
  assert.match(androidManifest, /android:windowSoftInputMode="adjustResize"/);
});

