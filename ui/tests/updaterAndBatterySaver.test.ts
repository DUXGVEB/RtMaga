import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";
import {
  batterySaverTargetFps,
  computeBatterySaverActivationTransition,
  getJsFrameRateCap,
  installAppFrameRatePacerOnHost,
  isAiEngineBlockedByBatterySaver,
  isBatterySaverActive,
  isLocalNmtPackBlockedByBatterySaver,
  setJsFrameRateCap,
  shouldShowBackgroundPermissionPrompt,
  type RafHost,
} from "../src/lib/batterySaverCore.ts";

const UI_ROOT = resolve(import.meta.dirname, "..");
const REPO_ROOT = resolve(UI_ROOT, "..");

test("Battery Saver AI activation transition disables active larger model and forces mlkit_fast without auto-enabling", () => {
  const activeQwen = computeBatterySaverActivationTransition(
    { engine: "local_nmt", localNmtModel: "qwen3_06b" },
    true
  );
  assert.deepEqual(activeQwen, {
    shouldForceDisableTranslate: true,
    nextEngine: "local_nmt",
    nextLocalNmtModel: "mlkit_fast",
  });

  const activeCloud = computeBatterySaverActivationTransition(
    { engine: "gemini", localNmtModel: "mlkit_fast" },
    true
  );
  assert.equal(activeCloud.shouldForceDisableTranslate, true);
  assert.equal(activeCloud.nextEngine, "local_nmt");
  assert.equal(activeCloud.nextLocalNmtModel, "mlkit_fast");

  const inactiveCloud = computeBatterySaverActivationTransition(
    { engine: "openrouter", localNmtModel: "hymt3_18b" },
    false
  );
  assert.equal(inactiveCloud.shouldForceDisableTranslate, false);
  assert.equal(inactiveCloud.nextEngine, "local_nmt");
  assert.equal(inactiveCloud.nextLocalNmtModel, "mlkit_fast");

  const activeFast = computeBatterySaverActivationTransition(
    { engine: "local_nmt", localNmtModel: "mlkit_fast" },
    true
  );
  assert.equal(activeFast.shouldForceDisableTranslate, false);

  assert.equal(isAiEngineBlockedByBatterySaver("local_nmt"), false);
  assert.equal(isAiEngineBlockedByBatterySaver("google_translate"), true);
  assert.equal(isAiEngineBlockedByBatterySaver("local_slm"), true);
  assert.equal(isAiEngineBlockedByBatterySaver("gemini"), true);
  assert.equal(isLocalNmtPackBlockedByBatterySaver("mlkit_fast"), false);
  assert.equal(isLocalNmtPackBlockedByBatterySaver("qwen3_06b"), true);
  assert.equal(isLocalNmtPackBlockedByBatterySaver("hymt3_18b"), true);
});

test("Background permission prompt only shows on first launch or new version when permissions are missing", () => {
  assert.equal(
    shouldShowBackgroundPermissionPrompt("1.0.0-release-beta", null, {
      notificationsGranted: false,
      ignoringBatteryOptimizations: true,
    }),
    true
  );
  assert.equal(
    shouldShowBackgroundPermissionPrompt("1.0.0-release-beta", "0.9.9", {
      notificationsGranted: true,
      ignoringBatteryOptimizations: false,
    }),
    true
  );
  assert.equal(
    shouldShowBackgroundPermissionPrompt("1.0.0-release-beta", "1.0.0-release-beta", {
      notificationsGranted: false,
      ignoringBatteryOptimizations: false,
    }),
    false
  );
  assert.equal(
    shouldShowBackgroundPermissionPrompt("1.0.0-release-beta", null, {
      notificationsGranted: true,
      ignoringBatteryOptimizations: true,
    }),
    false
  );
  assert.equal(
    shouldShowBackgroundPermissionPrompt("", null, {
      notificationsGranted: false,
      ignoringBatteryOptimizations: false,
    }),
    false
  );
});

test("Battery Saver FPS target mapping and RAF pacer throttle frames at 30fps and 60fps", () => {
  assert.equal(isBatterySaverActive("off"), false);
  assert.equal(isBatterySaverActive("fps60"), true);
  assert.equal(isBatterySaverActive("fps30"), true);
  assert.equal(batterySaverTargetFps("off"), 0);
  assert.equal(batterySaverTargetFps("fps60"), 60);
  assert.equal(batterySaverTargetFps("fps30"), 30);

  let nextId = 1;
  const queue = new Map<number, FrameRequestCallback>();
  const host: RafHost = {
    requestAnimationFrame(cb) {
      const id = nextId++;
      queue.set(id, cb);
      return id;
    },
    cancelAnimationFrame(id) {
      queue.delete(id);
    },
  };

  const uninstall = installAppFrameRatePacerOnHost(host);
  try {
    setJsFrameRateCap(30);
    assert.equal(getJsFrameRateCap(), 30);

    const delivered: number[] = [];
    const schedule = () => {
      host.requestAnimationFrame((ts) => {
        delivered.push(ts);
        if (ts < 100) schedule();
      });
    };
    schedule();

    for (let ts = 0; ts <= 100; ts += 8.33) {
      const pending = Array.from(queue.entries());
      queue.clear();
      for (const [, cb] of pending) {
        cb(ts);
      }
    }

    assert.ok(delivered.length >= 2 && delivered.length <= 4, `unexpected 30fps frames: ${delivered.length}`);
    for (let i = 1; i < delivered.length; i++) {
      assert.ok(delivered[i] - delivered[i - 1] >= 31.8);
    }

    const batchHits: number[] = [];
    host.requestAnimationFrame((ts) => batchHits.push(ts));
    host.requestAnimationFrame((ts) => batchHits.push(ts));
    const pendingBatch = Array.from(queue.entries());
    queue.clear();
    for (const [, cb] of pendingBatch) cb(200);
    assert.deepEqual(batchHits, [200, 200]);

    setJsFrameRateCap(60);
    assert.equal(getJsFrameRateCap(), 60);
    const delivered60: number[] = [];
    const schedule60 = () => {
      host.requestAnimationFrame((ts) => {
        delivered60.push(ts);
        if (ts < 100) schedule60();
      });
    };
    schedule60();
    for (let ts = 0; ts <= 100; ts += 8.33) {
      const pending = Array.from(queue.entries());
      queue.clear();
      for (const [, cb] of pending) cb(ts);
    }
    assert.ok(delivered60.length >= 5 && delivered60.length <= 7, `unexpected 60fps frames: ${delivered60.length}`);
    for (let i = 1; i < delivered60.length; i++) {
      assert.ok(delivered60[i] - delivered60[i - 1] >= 15.0);
    }

    setJsFrameRateCap(0);
    assert.equal(getJsFrameRateCap(), 0);
  } finally {
    uninstall();
  }
});

test("Battery Saver UI uses Toggle -> 60/30/Off pill, preserves reduceMotion, and greys out larger AI models", () => {
  const a11y = readFileSync(
    resolve(UI_ROOT, "src/lib/components/settings/SettingsAccessibilityView.svelte"),
    "utf8"
  );
  const readerSettings = readFileSync(
    resolve(UI_ROOT, "src/lib/components/settings/SettingsReaderView.svelte"),
    "utf8"
  );
  const readerPage = readFileSync(resolve(UI_ROOT, "src/pages/Reader.svelte"), "utf8");
  const packPicker = readFileSync(
    resolve(UI_ROOT, "src/lib/components/LocalNmtPackPicker.svelte"),
    "utf8"
  );

  assert.match(a11y, /a11yReduceMotionTitle/);
  assert.match(a11y, /\{#if !batterySaverOn\}/);
  assert.match(a11y, /value: "fps60"/);
  assert.match(a11y, /value: "fps30"/);
  assert.match(a11y, /value: "off"/);
  assert.doesNotMatch(a11y, /reduceMotion\s*=\s*true/);

  assert.match(readerPage, /a11yBatterySaverTitle/);
  assert.match(readerPage, /applyBatterySaverMode/);
  assert.match(readerSettings, /value="google_translate" disabled=\{batterySaverOn\}/);
  assert.match(readerSettings, /value="gemini" disabled=\{batterySaverOn\}/);
  assert.match(packPicker, /lockedByBatterySaver/);
  assert.match(packPicker, /filter: grayscale\(1\)/);
});

test("NotificationDrawer pins action-required alerts at top and renders merged error summary details", () => {
  const drawer = readFileSync(
    resolve(UI_ROOT, "src/lib/components/NotificationDrawer.svelte"),
    "utf8"
  );
  assert.match(drawer, /update_action_required/);
  assert.match(drawer, /update_error_summary/);
  assert.match(drawer, /parseSummaryEntries/);
  assert.match(drawer, /notifActionRequiredBadge/);
});

test("App.svelte gates BackgroundPermissionModal after splash and syncs Android PowerSave on foreground only", () => {
  const app = readFileSync(resolve(UI_ROOT, "src/App.svelte"), "utf8");
  const mainActivity = readFileSync(
    resolve(
      REPO_ROOT,
      "src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/MainActivity.kt"
    ),
    "utf8"
  );

  assert.match(app, /handleIntroComplete/);
  assert.match(app, /BackgroundPermissionModal/);
  assert.match(app, /rtmaga:power-save-mode-changed/);
  assert.match(app, /installAppFrameRatePacer/);

  assert.match(mainActivity, /ACTION_POWER_SAVE_MODE_CHANGED/);
  assert.match(mainActivity, /unregisterPowerSaveObserver/);
  assert.match(mainActivity, /applyFrameRateCap/);
  assert.match(mainActivity, /setRequestedFrameRate/);
  assert.match(mainActivity, /onRequestPermissionsResult/);

  const deviceEnv = readFileSync(
    resolve(
      REPO_ROOT,
      "src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/DeviceEnvPlugin.kt"
    ),
    "utf8"
  );
  const offscreen = readFileSync(
    resolve(
      REPO_ROOT,
      "src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/OffscreenWebViewPlugin.kt"
    ),
    "utf8"
  );
  const permModal = readFileSync(
    resolve(UI_ROOT, "src/lib/components/BackgroundPermissionModal.svelte"),
    "utf8"
  );

  assert.match(deviceEnv, /ACTION_APP_NOTIFICATION_SETTINGS/);
  assert.match(deviceEnv, /areAppNotificationsEnabled/);
  assert.match(offscreen, /releaseSimpleSessionPermit/);
  assert.match(offscreen, /onAbort/);
  assert.match(permModal, /rtmaga:permissions-changed/);
  assert.match(permModal, /visibilitychange/);
});

test("Settings dedupes notification refresh, HeroTransition starts on tick, FPS caps cover all CSS/WAAPI/drag animations, and Network layout avoids overflow", () => {
  const settingsPage = readFileSync(resolve(UI_ROOT, "src/pages/Settings.svelte"), "utf8");
  const hero = readFileSync(
    resolve(UI_ROOT, "src/lib/components/HeroTransitionLayer.svelte"),
    "utf8"
  );
  const mainTs = readFileSync(resolve(UI_ROOT, "src/main.ts"), "utf8");
  const bootAppearance = readFileSync(resolve(UI_ROOT, "src/lib/bootAppearance.ts"), "utf8");
  const stackDeck = readFileSync(resolve(UI_ROOT, "src/lib/components/StackDeck.svelte"), "utf8");
  const bookLogo = readFileSync(
    resolve(UI_ROOT, "src/lib/components/MinimalistBookLogo.svelte"),
    "utf8"
  );
  const netPanel = readFileSync(
    resolve(UI_ROOT, "src/lib/components/NetworkProtectionPanel.svelte"),
    "utf8"
  );
  const css = readFileSync(resolve(UI_ROOT, "src/app.css"), "utf8");
  const urlMangaRs = readFileSync(
    resolve(REPO_ROOT, "src-tauri/src/services/url_manga.rs"),
    "utf8"
  );
  const mangaCoreMod = readFileSync(
    resolve(REPO_ROOT, "crates/mangacore/src/url_manga/mod.rs"),
    "utf8"
  );
  const offscreen = readFileSync(
    resolve(
      REPO_ROOT,
      "src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/OffscreenWebViewPlugin.kt"
    ),
    "utf8"
  );

  assert.match(settingsPage, /rtmaga:permissions-changed/);
  assert.match(settingsPage, /lastNotifPermCheckMs/);
  assert.match(settingsPage, /use:bodyPortal=\{\{ zIndex: 25, lockScroll: false \}\}/);
  assert.match(hero, /void tick\(\)\.then\(/);
  assert.match(mainTs, /installAppFrameRatePacer\(\)/);
  assert.match(bootAppearance, /setJsFrameRateCap/);
  assert.match(stackDeck, /dragRafId/);
  assert.match(bookLogo, /const subStep = 1 \/ 120/);
  assert.match(css, /:root\[data-fps-cap="30"\] \*/);
  assert.match(css, /:root\[data-fps-cap="60"\] \*/);
  assert.match(css, /:root\[data-fps-cap="30"\] \.lattice-cell/);
  assert.match(css, /:root\[data-fps-cap="60"\] \.lattice-cell/);
  assert.match(css, /\.seg-spring-host\s*\{[\s\S]*?overflow:\s*hidden;/);
  assert.doesNotMatch(css, /mix-blend-mode:\s*difference/);
  assert.doesNotMatch(netPanel, /netAdvancedProxyToggle[\s\S]{0,120}whitespace-nowrap/);
  assert.doesNotMatch(netPanel, /whitespace-nowrap[\s\S]{0,120}netAdvancedProxyToggle/);
  assert.match(netPanel, /overflow-hidden rounded-\[12px\]/);
  assert.match(urlMangaRs, /fetch_series_chapters_webview_fast/);
  assert.match(mangaCoreMod, /UPDATE_WEBVIEW_SNAPSHOT_JS/);
  assert.match(offscreen, /shouldBlockLightweightSubresource/);
});
