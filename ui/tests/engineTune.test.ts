import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  ENGINE_LEVEL_MAX,
  ENGINE_LEVEL_MIN,
  PREVIEW_MAX_VISIBLE_IMAGES,
  ROLLER_HOLD_MS,
  ROLLER_STEP_PX,
  applySingleUndo,
  canUseUndo,
  clampEngineLevel,
  clearPickedTargetSamples,
  confirmLevelWithUndo,
  createRollerGesture,
  formatElapsedTimer,
  formatEngineLevel,
  getCanvasWarningButtonTheme,
  getTargetSpecs,
  hasPickedSamples,
  isLateResult,
  isValidTargetTap,
  resolvePreviewImageSrc,
  rollerPointerDown,
  rollerPointerMove,
  rollerPointerUp,
  slicePreviewImages,
  tryBeginSingleTask,
} from "../src/lib/engineTuneModel.ts";
import { formatForceStopReason, getEngineTuneStrings } from "../src/lib/engineTuneStrings.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..", "..");

function readRepoFile(relPath: string): string {
  return fs.readFileSync(path.join(REPO_ROOT, relPath), "utf8");
}

test("roller requires 200ms hold, low sensitivity, clamps -40..+40, resets on cancel", () => {
  assert.equal(ENGINE_LEVEL_MIN, -40);
  assert.equal(ENGINE_LEVEL_MAX, 40);
  assert.equal(ROLLER_HOLD_MS, 200);
  assert.ok(ROLLER_STEP_PX >= 20, "roller sensitivity must remain low");

  let g = createRollerGesture(0);
  g = rollerPointerDown(g, 300, 1000, 0);
  g = rollerPointerMove(g, 180, 1150);
  assert.equal(g.unlocked, false, "moving before 200ms must not unlock roller");
  assert.equal(g.draftLevel, 0);

  g = rollerPointerMove(g, 200, 1210);
  assert.equal(g.unlocked, true, "holding >= 200ms unlocks roller");
  assert.equal(g.draftLevel, 0, "unlocking anchors without jumping");

  g = rollerPointerMove(g, 200 - ROLLER_STEP_PX, 1260);
  assert.equal(g.draftLevel, 1, "one low-sensitivity step up gives +1");
  assert.equal(formatEngineLevel(g.draftLevel), "+1");

  g = rollerPointerMove(g, 200 - ROLLER_STEP_PX * 60, 1300);
  assert.equal(g.draftLevel, 40, "rolling past +40 clamps to +40");

  g = rollerPointerMove(g, 200 + ROLLER_STEP_PX * 60, 1350);
  assert.equal(g.draftLevel, -40, "rolling past -40 clamps to -40");

  const up = rollerPointerUp(g);
  assert.equal(up.changed, true);
  assert.equal(up.proposedLevel, -40);
  assert.equal(clampEngineLevel(0), 0);
});

test("undo restores previous confirmed level once and disables until next confirmation", () => {
  let state = { activeLevel: 0, undoLevel: null as number | null };
  assert.equal(canUseUndo(state), false);

  state = confirmLevelWithUndo(state, 5);
  assert.equal(state.activeLevel, 5);
  assert.equal(canUseUndo(state), true);

  state = applySingleUndo(state);
  assert.equal(state.activeLevel, 0);
  assert.equal(canUseUndo(state), false, "undo dimmed after 1 use");

  const again = applySingleUndo(state);
  assert.deepEqual(again, state, "second undo is a no-op");

  state = confirmLevelWithUndo(state, -12);
  assert.equal(state.activeLevel, -12);
  assert.equal(canUseUndo(state), true, "next confirmation re-enables undo");
});

test("target tables define exact 8 manga targets and 6 source targets with 2 samples for images/cards", () => {
  const mangaSpecs = getTargetSpecs("manga");
  assert.deepEqual(
    mangaSpecs.map((s) => s.key),
    [
      "story_images",
      "title",
      "cover",
      "tags",
      "chapter_list",
      "prev_chapter",
      "next_chapter",
      "home_button",
    ]
  );
  assert.equal(mangaSpecs[0].requiredSamples, 2);

  const sourceSpecs = getTargetSpecs("source");
  assert.deepEqual(
    sourceSpecs.map((s) => s.key),
    ["manga_cards", "title", "cover", "next_page", "tag_filter", "search_box"]
  );
  assert.equal(sourceSpecs[0].requiredSamples, 2);
});

test("scroll or swipe while picking does not register as target tap", () => {
  assert.equal(
    isValidTargetTap({
      downX: 100,
      downY: 200,
      upX: 104,
      upY: 203,
      durationMs: 120,
      touchSlopPx: 18,
    }),
    true,
    "short tap within touch slop counts"
  );
  assert.equal(
    isValidTargetTap({
      downX: 100,
      downY: 200,
      upX: 100,
      upY: 290,
      durationMs: 180,
      touchSlopPx: 18,
    }),
    false,
    "vertical scroll does not count as tap"
  );
  assert.equal(
    isValidTargetTap({
      downX: 100,
      downY: 200,
      upX: 170,
      upY: 200,
      durationMs: 150,
      touchSlopPx: 18,
    }),
    false,
    "horizontal swipe does not count as tap"
  );
  assert.equal(
    isValidTargetTap({
      downX: 100,
      downY: 200,
      upX: 101,
      upY: 201,
      durationMs: 600,
      touchSlopPx: 18,
    }),
    false,
    "long press >= 450ms does not count as tap"
  );
  assert.equal(
    isValidTargetTap({
      downX: 100,
      downY: 200,
      upX: 100,
      upY: 200,
      durationMs: 80,
      touchSlopPx: 18,
      multiTouch: true,
    }),
    false,
    "multi-touch gesture does not count as tap"
  );
});

test("preview slices 40 changes to max 10 visible thumbnails plus +30 badge", () => {
  const fortyChanges = Array.from({ length: 40 }, (_, i) => ({
    url: `https://cdn.example.invalid/p${i + 1}.jpg`,
    change: i % 2 === 0 ? "added" : "removed",
  }));
  const sliced = slicePreviewImages(fortyChanges);
  assert.equal(PREVIEW_MAX_VISIBLE_IMAGES, 10);
  assert.equal(sliced.visible.length, 10);
  assert.equal(sliced.overflowCount, 30);
  assert.equal(sliced.overflowLabel, "+30");

  const small = slicePreviewImages(fortyChanges.slice(0, 6));
  assert.equal(small.visible.length, 6);
  assert.equal(small.overflowCount, 0);
  assert.equal(small.overflowLabel, null);
});

test("single-flight gate prevents duplicate tasks on rapid taps and drops late results", () => {
  const first = tryBeginSingleTask({ running: false, activeSeq: 0 });
  assert.equal(first.accepted, true);
  assert.equal(first.seq, 1);

  const duplicate = tryBeginSingleTask(first.next);
  assert.equal(duplicate.accepted, false, "rapid tap cannot spawn second task");

  const afterForceStop = { running: false, activeSeq: first.seq + 1 };
  assert.equal(isLateResult(afterForceStop, first.seq), true, "late result after force stop is dropped");
  assert.equal(formatElapsedTimer(65), "01:05");
});

test("canvas warning button placement and light/dark theme primary colors match spec", () => {
  const light = getCanvasWarningButtonTheme("light");
  assert.equal(light.continueOrder, "left");
  assert.equal(light.cancelOrder, "right");
  assert.equal(light.cancelIsPrimary, true);
  assert.equal(light.cancelBg, "#111111");
  assert.equal(light.cancelFg, "#ffffff");

  const dark = getCanvasWarningButtonTheme("dark");
  assert.equal(dark.continueOrder, "left");
  assert.equal(dark.cancelOrder, "right");
  assert.equal(dark.cancelIsPrimary, true);
  assert.equal(dark.cancelBg, "#ffffff");
  assert.equal(dark.cancelFg, "#111111");
});

test("Vietnamese strings match exact user copy and all 7 locales resolve cleanly", () => {
  const vi = getEngineTuneStrings("vi");
  assert.equal(vi.tuneEngineLabel, "Tùy chỉnh engine");
  assert.equal(vi.reportWrongLabel, "Báo sai");
  assert.equal(
    vi.mangaScopeWarning,
    "Trình chỉnh sửa engine này sẽ mở rộng hoặc thu hẹp phạm vi lấy ảnh"
  );
  assert.equal(
    vi.sourceScopeWarning,
    "Trình chỉnh sửa engine này sẽ mở rộng hoặc thu hẹp phạm vi lấy truyện"
  );
  assert.equal(
    vi.waitDoNotExitWarning,
    "Không được thoát app lúc này. Thoát sẽ dừng ngay và giữ kết quả cũ."
  );
  assert.equal(vi.waitTestingFiltersNote, "Đang thử bộ lọc");
  assert.equal(vi.openInWebViewBtn, "Đọc bằng WebView");
  assert.equal(vi.readInAppReaderBtn, "Đọc bằng trình đọc của app");
  assert.equal(
    vi.canvasReportWrongWarning,
    "Báo sai với truyện dùng canvas có thể làm sai lệch nhận diện về sau và không cải thiện, ưu tiên đọc bằng WebView."
  );
  assert.equal(vi.restoreOldRuleBtn, "Khôi phục cách lấy cũ");
  assert.ok(formatForceStopReason("timeout_60s", vi).includes("60"));
  assert.ok(formatForceStopReason("webview_crash", vi).includes("WebView"));

  for (const lang of ["en", "vi", "zh", "ja", "ru", "ko", "th"] as const) {
    const dict = getEngineTuneStrings(lang);
    assert.ok(dict.tuneEngineLabel.length > 0);
    assert.ok(dict.reportWrongLabel.length > 0);
    assert.ok(dict.forceStopBtn.length > 0);
  }
});

test("menus, portrait lock, non-notification-shade force stop, and WebView picker safety invariants hold in source", () => {
  const readerSvelte = readRepoFile("ui/src/pages/Reader.svelte");
  const browseSvelte = readRepoFile("ui/src/pages/Browse.svelte");
  const waitOverlay = readRepoFile("ui/src/lib/components/EngineWaitOverlay.svelte");
  const previewModal = readRepoFile("ui/src/lib/components/EnginePreviewModal.svelte");
  const manifestXml = readRepoFile("src-tauri/gen/android/app/src/main/AndroidManifest.xml");
  const mainActivity = readRepoFile(
    "src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/MainActivity.kt"
  );
  const webviewPlugin = readRepoFile(
    "src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/OffscreenWebViewPlugin.kt"
  );

  assert.ok(readerSvelte.includes("<EngineLevelRoller"), "Reader menu includes Tune engine roller");
  assert.ok(readerSvelte.includes("tuneStrings.reportWrongLabel"), "Reader menu includes Report wrong");
  assert.ok(browseSvelte.includes("<EngineLevelRoller"), "Source menu includes Tune engine roller");
  assert.ok(browseSvelte.includes("tuneStrings.reportWrongLabel"), "Source menu includes Report wrong");

  assert.ok(waitOverlay.includes("registerBackInterceptor(() => true)"), "Wait overlay ignores Back");
  assert.ok(waitOverlay.includes("setKeepScreenOn(true)"), "Wait overlay keeps screen awake");
  assert.ok(previewModal.includes("overflow-hidden"), "Preview modal fits single non-scrolling screen");

  const activityTags = manifestXml.match(/<activity\b[\s\S]*?>/g) ?? [];
  assert.ok(activityTags.length >= 1, "Manifest declares activity");
  for (const tag of activityTags) {
    assert.ok(
      tag.includes('android:screenOrientation="portrait"'),
      "Every Activity in AndroidManifest must lock portrait orientation"
    );
  }
  assert.ok(
    manifestXml.includes(".TaskRemovedCleanupService"),
    "TaskRemovedCleanupService registered for swipe-close cleanup"
  );

  assert.ok(mainActivity.includes("ACTION_SCREEN_OFF"), "Screen lock triggers force stop");
  assert.ok(mainActivity.includes("isPhoneCallCoveringApp"), "Phone call covering triggers force stop");
  const focusBlock = mainActivity.slice(
    mainActivity.indexOf("override fun onWindowFocusChanged"),
    mainActivity.indexOf("override fun onConfigurationChanged")
  );
  assert.ok(
    !focusBlock.includes("notifyEngineForceStop"),
    "Pulling notification shade (onWindowFocusChanged false) must never trigger force stop"
  );

  assert.ok(
    webviewPlugin.includes("PORTRAIT_LOCK_JS"),
    "WebViews inject portrait lock script blocking screen.orientation.lock"
  );
  assert.ok(
    webviewPlugin.includes("override fun onShowCustomView"),
    "WebViews enforce portrait even for fullscreen video"
  );
  const pickerSection = webviewPlugin.slice(webviewPlugin.indexOf("fun openTargetPickerSession"));
  assert.ok(
    !pickerSection.includes("addJavascriptInterface"),
    "Target picker WebView must never expose native JS bridge to web pages"
  );
  assert.ok(
    pickerSection.includes("buildPickerAutoScrollLazyJs"),
    "Target picker auto-scrolls to trigger lazy-loaded images"
  );
  assert.ok(
    pickerSection.includes("scaledTouchSlop"),
    "Target picker uses touch slop so scroll/swipe does not count as tap"
  );
});

test("unexpected conditions, captcha pause/resume, atomic/corrupt rules, and canvas session-only invariants", () => {
  const backendService = readRepoFile("src-tauri/src/services/engine_tune.rs");
  const backendRepo = readRepoFile("src-tauri/src/repo/domain_rules.rs");
  const frontendStore = readRepoFile("ui/src/lib/stores/engineTune.svelte.ts");
  const fetchFailureModal = readRepoFile("ui/src/lib/components/FetchFailureModal.svelte");
  const canvasModal = readRepoFile("ui/src/lib/components/CanvasChoiceModal.svelte");

  assert.ok(backendService.includes('"network_lost"'), "Network loss triggers force stop");
  assert.ok(backendService.includes('"low_memory"'), "Low RAM triggers force stop");
  assert.ok(backendService.includes('"low_storage"'), "Low storage triggers force stop");
  assert.ok(backendService.includes('"webview_crash"'), "WebView crash triggers force stop");
  assert.ok(backendService.includes('"timeout_60s"'), "60s no-progress watchdog triggers force stop");
  assert.ok(
    backendService.includes("startup_recover_engine_tune") &&
      backendService.includes("engine_tune_tmp"),
    "Startup recovery removes temp files and reports interrupted task"
  );
  assert.ok(
    backendRepo.includes("pool.begin().await") && backendRepo.includes("tx.commit().await"),
    "Domain rules persist atomically via SQLite transaction"
  );
  assert.ok(
    backendRepo.includes("rule.compute_checksum() == stored_checksum"),
    "Corrupted rule file falls back to default engine safely"
  );
  assert.ok(
    backendService.includes("CanvasScopeMode::CanvasSessionOnly") &&
      backendService.includes("set_session_canvas_rule"),
    "Canvas manga tuning and report-wrong never persist domain rules"
  );
  assert.ok(
    backendService.includes('"login_required"') && backendService.includes('"paid_content"'),
    "Login-gated and paid content are never bypassed"
  );

  assert.ok(
    frontendStore.includes('setEngineTuneCaptchaPaused("paused")') &&
      frontendStore.includes("waitingOpen = false") &&
      frontendStore.includes("solveHostChallenge") &&
      frontendStore.includes('setEngineTuneCaptchaPaused("running")'),
    "CAPTCHA pauses timer, hides wait screen, opens manual WebView, then resumes"
  );
  assert.ok(
    frontendStore.includes('res.status === "captcha_blocked"') &&
      frontendStore.includes("captchaStillBlocked"),
    "Persistent CAPTCHA stops retrying and suggests WebView reading"
  );
  assert.ok(
    frontendStore.includes("discardUnconfirmedWork"),
    "Exiting during selection or preview discards unconfirmed state"
  );
  assert.ok(
    fetchFailureModal.includes("disabled={busy || canvasHtmlCount <= 0}"),
    "App reader option is dimmed and disabled when canvas chapter has no HTML/CSS images"
  );
  assert.ok(
    canvasModal.includes("btnTheme.cancelBg") && canvasModal.includes("btnTheme.cancelFg"),
    "Canvas report-wrong warning renders Cancel on right as primary black in light / white in dark"
  );
});

test("USB bugfixes 1, 3-UI, 4, 5, 6, 7 contracts are wired across backend and UI", () => {
  const backendService = readRepoFile("src-tauri/src/services/engine_tune.rs");
  const sourcesService = readRepoFile("src-tauri/src/services/sources.rs");
  const urlMangaService = readRepoFile("src-tauri/src/services/url_manga.rs");
  const kotlinPlugin = readRepoFile(
    "src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/OffscreenWebViewPlugin.kt"
  );
  const previewModal = readRepoFile("ui/src/lib/components/EnginePreviewModal.svelte");
  const frontendStore = readRepoFile("ui/src/lib/stores/engineTune.svelte.ts");

  assert.ok(
    backendService.includes("url_manga_client_or_err") &&
      backendService.includes("fetch_html_with_url"),
    "Bug 1: static manga engine tune fetch must use url_manga_client with auth sessions"
  );
  assert.ok(
    kotlinPlugin.includes("ls-is-cached") && kotlinPlugin.includes("makeAncSel"),
    "Bug 1: picker JS must drop dynamic lazy classes and prefer stable ancestor classes over per-page ids"
  );
  assert.ok(
    urlMangaService.includes('"engine-tune-expansion-partial"') &&
      frontendStore.includes('"engine-tune-expansion-partial"'),
    "Bug 3: failed expansion images must emit backend event and notify user in UI"
  );
  assert.ok(
    backendService.includes("rewrite_preview_diff_tokens") &&
      backendService.includes("encode_cover_token") &&
      previewModal.includes("resolvePreviewImageSrc") &&
      previewModal.includes("imgProxyUrl"),
    "Bug 4: preview diff image URLs must be signed with image_proxy tokens and rendered via imgProxyUrl"
  );
  const applyRuleIdx = sourcesService.indexOf("async fn apply_saved_source_domain_rule");
  const applyRuleBody = sourcesService.slice(applyRuleIdx, applyRuleIdx + 1500);
  assert.ok(
    applyRuleBody.includes("SourceWebViewDom") && applyRuleBody.includes("fetch_tier3_html"),
    "Bug 5: apply_saved_source_domain_rule must fetch Tier 3 rendered DOM when stopped engine is SourceWebViewDom"
  );
  const confirmIdx = backendService.indexOf("pub(crate) async fn confirm_engine_level_change");
  const undoIdx = backendService.indexOf("pub(crate) async fn undo_engine_level_change");
  const confirmBody = backendService.slice(confirmIdx, undoIdx);
  assert.ok(
    confirmBody.includes("log_domain_str(raw_url)") &&
      !confirmBody.includes("log_domain_str(&domain)"),
    "Bug 6: confirm_engine_level_change must pass raw_url to log_domain_str so host is never unknown"
  );
  assert.ok(
    backendService.includes("tokio::time::interval_at(") &&
      !backendService.includes("tokio::time::interval(Duration::from_secs(1))"),
    "Bug 7: watchdog must delay first tick by 1s using interval_at"
  );
  assert.equal(
    resolvePreviewImageSrc("signed_tok_abc", (tok) => `http://img.localhost/${tok}`),
    "http://img.localhost/signed_tok_abc",
    "Bug 4: opaque signed preview tokens must route through imgProxyUrl"
  );
  assert.equal(
    resolvePreviewImageSrc("data:image/png;base64,AA==", (tok) => `http://img.localhost/${tok}`),
    "data:image/png;base64,AA==",
    "Bug 4: data URLs remain untouched"
  );
  for (const lang of ["vi", "en", "zh", "ja", "ko", "ru", "th"] as const) {
    const msg = getEngineTuneStrings(lang).expansionImagesFailed(3);
    assert.ok(msg.includes("3"), `Bug 3: ${lang} expansion failure toast must include failed count`);
  }
});

test("report wrong modal supports clearing one picked target or all picked targets", () => {
  const initial = {
    story_images: [{ id: 1 }, { id: 2 }],
    title: [{ id: 3 }],
  };
  assert.equal(hasPickedSamples(initial), true);
  assert.equal(hasPickedSamples({}), false);
  assert.equal(hasPickedSamples({ title: [] }), false);

  const afterClearOne = clearPickedTargetSamples(initial, "story_images");
  assert.deepEqual(Object.keys(afterClearOne), ["title"]);
  assert.equal(initial.story_images.length, 2, "must not mutate original picked map");
  assert.equal(hasPickedSamples(afterClearOne), true);

  const afterClearMissing = clearPickedTargetSamples(afterClearOne, "cover");
  assert.deepEqual(Object.keys(afterClearMissing), ["title"]);

  const afterClearLast = clearPickedTargetSamples(afterClearOne, "title");
  assert.equal(hasPickedSamples(afterClearLast), false);

  for (const lang of ["vi", "en", "zh", "ja", "ko", "ru", "th"] as const) {
    const strings = getEngineTuneStrings(lang);
    assert.ok(strings.clearTargetBtn.length > 0, `${lang} must define clearTargetBtn`);
    assert.ok(strings.clearAllPickedBtn.length > 0, `${lang} must define clearAllPickedBtn`);
  }

  const modalSrc = readRepoFile("ui/src/lib/components/ReportWrongModal.svelte");
  const storeSrc = readRepoFile("ui/src/lib/stores/engineTune.svelte.ts");
  assert.ok(
    modalSrc.includes("clearPickedTarget(spec.key)") &&
      modalSrc.includes("clearAllPickedTargets()"),
    "ReportWrongModal must wire per-target and clear-all actions"
  );
  assert.ok(
    storeSrc.includes("function clearPickedTarget(") &&
      storeSrc.includes("function clearAllPickedTargets("),
    "engineTuneStore must expose clearPickedTarget and clearAllPickedTargets"
  );
});

test("chapter tune UI, Vietnamese copy, text-only preview badges, and draggable crosshair picker invariants hold", () => {
  const vi = getEngineTuneStrings("vi");
  assert.equal(
    vi.chapterScopeWarning,
    "Trình chỉnh sửa engine này sẽ mở rộng hoặc thu hẹp phạm vi tìm chap"
  );
  assert.ok(vi.reasonEmptyChapters.length > 0);
  for (const lang of ["vi", "en", "zh", "ja", "ko", "ru", "th"] as const) {
    const s = getEngineTuneStrings(lang);
    assert.ok(s.chapterScopeWarning.length > 0, `${lang} must define chapterScopeWarning`);
    assert.ok(s.reasonEmptyChapters.length > 0, `${lang} must define reasonEmptyChapters`);
  }
  assert.deepEqual(getTargetSpecs("chapter"), [], "chapter tune must not expose Report Wrong targets");

  const mangaSvelte = readRepoFile("ui/src/pages/Manga.svelte");
  assert.ok(mangaSvelte.includes("<EngineLevelRoller"), "Manga page must render Tune engine roller");
  assert.ok(mangaSvelte.includes('kind: "chapter"'), "Manga page must bind EngineTuneKind chapter");
  assert.ok(
    !mangaSvelte.includes("openReportWrong"),
    "Manga chapter tune menu must not include Report Wrong"
  );

  const canvasModal = readRepoFile("ui/src/lib/components/CanvasChoiceModal.svelte");
  assert.ok(
    canvasModal.includes("chapterScopeWarning"),
    "Confirm modal must display chapterScopeWarning for chapter kind"
  );

  const previewModal = readRepoFile("ui/src/lib/components/EnginePreviewModal.svelte");
  assert.ok(
    previewModal.includes('tc.fieldKey === "added"') &&
      previewModal.includes('tc.fieldKey === "removed"'),
    "EnginePreviewModal must render added/removed text badges for text-only chapter diff"
  );

  const webviewPlugin = readRepoFile(
    "src-tauri/gen/android/app/src/main/java/com/rtmaga/reader/OffscreenWebViewPlugin.kt"
  );
  const pickerSection = webviewPlugin.slice(webviewPlugin.indexOf("fun openTargetPickerSession"));
  assert.ok(
    webviewPlugin.includes("class TargetCrosshairView"),
    "Picker must draw floating draggable circular crosshair TargetCrosshairView"
  );
  assert.ok(
    pickerSection.includes("var isSelectMode = false"),
    "Picker must default to Browse mode so users can close ads before dragging crosshair"
  );
  assert.ok(
    pickerSection.includes("TargetCrosshairView("),
    "Picker session must mount TargetCrosshairView overlay over WebView"
  );
  assert.ok(
    pickerSection.includes("commitCrosshairSample"),
    "Picker must only commit element when user taps Done"
  );
  assert.ok(
    webviewPlugin.includes("window.visualViewport"),
    "Crosshair picker must map viewport fractions via visualViewport for accurate targeting under zoom/wide viewport"
  );
  assert.ok(
    !pickerSection.includes("addJavascriptInterface"),
    "Crosshair picker must still never expose addJavascriptInterface"
  );

  const migration34 = readRepoFile(
    "src-tauri/migrations/0034_domain_extraction_rules_chapter_kind.sql"
  );
  assert.ok(
    migration34.includes("'chapter'") && migration34.includes("chapter_tune_undo_snapshots"),
    "Migration 0034 must allow chapter kind and create chapter_tune_undo_snapshots table"
  );
});

test("per-manga Save button next to Undo and tick button next to every roller hold draft until confirmed", async () => {
  const model = await import("../src/lib/engineTuneModel.ts");
  assert.equal(typeof model.canCommitRollerDraft, "function", "must export canCommitRollerDraft");
  assert.equal(typeof model.commitRollerDraft, "function", "must export commitRollerDraft");
  assert.equal(model.canCommitRollerDraft(0, 0), false);
  assert.equal(model.canCommitRollerDraft(0, 5), true);
  assert.equal(model.canCommitRollerDraft(5, 5), false);
  assert.deepEqual(model.commitRollerDraft(0, 12), { shouldConfirm: true, proposedLevel: 12 });
  assert.deepEqual(model.commitRollerDraft(12, 12), { shouldConfirm: false, proposedLevel: 12 });

  let g = createRollerGesture(0);
  g = rollerPointerDown(g, 300, 1000, 0);
  g = rollerPointerMove(g, 300, 1220);
  g = rollerPointerMove(g, 300 - ROLLER_STEP_PX * 3, 1260);
  const up1 = rollerPointerUp(g);
  assert.equal(up1.proposedLevel, 3);
  g = rollerPointerDown(up1.nextState, 300, 2000, up1.proposedLevel);
  g = rollerPointerMove(g, 300, 2220);
  g = rollerPointerMove(g, 300 - ROLLER_STEP_PX * 2, 2260);
  const up2 = rollerPointerUp(g);
  assert.equal(up2.proposedLevel, 5, "multi-drag must accumulate from held draft level");

  for (const lang of ["vi", "en", "zh", "ja", "ko", "ru", "th"] as const) {
    const s = getEngineTuneStrings(lang);
    assert.ok(s.saveLabel.length > 0, `${lang} must define saveLabel`);
    assert.ok(s.savedLabel.length > 0, `${lang} must define savedLabel`);
    assert.ok(s.savedFilterToast.length > 0, `${lang} must define savedFilterToast`);
    assert.ok(s.restoredAllFiltersToast.length > 0, `${lang} must define restoredAllFiltersToast`);
    assert.ok(s.confirmLevelAria.length > 0, `${lang} must define confirmLevelAria`);
  }

  const rollerSrc = readRepoFile("ui/src/lib/components/EngineLevelRoller.svelte");
  const pointerUpBlock = rollerSrc.slice(
    rollerSrc.indexOf("function handlePointerUp"),
    rollerSrc.indexOf("</script>")
  );
  assert.ok(
    !pointerUpBlock.includes("onProposeLevel("),
    "Releasing roller must NOT open confirm dialog; only clicking the tick button may call onProposeLevel"
  );
  assert.ok(
    rollerSrc.includes("handleConfirmLevel") &&
      rollerSrc.includes("<Check") &&
      rollerSrc.includes("onSave"),
    "EngineLevelRoller must render tick Check button next to roller and Save button next to Undo"
  );

  const readerSrc = readRepoFile("ui/src/pages/Reader.svelte");
  const mangaSrc = readRepoFile("ui/src/pages/Manga.svelte");
  const browseSrc = readRepoFile("ui/src/pages/Browse.svelte");
  assert.ok(
    readerSrc.includes("savePinnedEngine") && readerSrc.includes("isPinned="),
    "Reader must wire per-manga Save button"
  );
  assert.ok(
    mangaSrc.includes("savePinnedEngine") && mangaSrc.includes("isPinned="),
    "Manga details chapter roller must wire per-manga Save button"
  );
  assert.ok(
    !browseSrc.includes("savePinnedEngine"),
    "Browse source roller must not save per-manga pins"
  );

  const migration35 = readRepoFile("src-tauri/migrations/0035_manga_pinned_engines.sql");
  assert.ok(
    migration35.includes("manga_pinned_engines") && migration35.includes("ON DELETE CASCADE"),
    "Migration 0035 must create per-manga manga_pinned_engines table"
  );
});



