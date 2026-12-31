import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import {
  clampEngineLevel,
  clearPickedTargetSamples,
  getTargetSpecs,
  isLateResult,
  tryBeginSingleTask,
  type TaskGateState,
} from "../engineTuneModel";
import { formatForceStopReason, getEngineTuneStrings } from "../engineTuneStrings";
import type {
  EnginePreviewDiff,
  EngineTuneKind,
  EngineTuneStateView,
  PickedElementSample,
  SavedFilterRule,
  StoppedEngineKind,
} from "../types";
import { fetchFailureStore } from "./fetchFailure.svelte";
import { settingsStore } from "./settings.svelte";
import { toasts } from "./toast.svelte";

export interface EngineTuneContext {
  url: string;
  kind: EngineTuneKind;
  isCanvas: boolean;
  mangaId?: number | null;
  chapterUrl?: string | null;
  crossCheckUrl?: string | null;
  onReloadApplied?: () => void;
}

export interface PendingLevelConfirm {
  ctx: EngineTuneContext;
  previousLevel: number;
  proposedLevel: number;
  stoppedEngine: StoppedEngineKind | null;
}

export interface ActivePreviewState {
  mode: "level" | "report_wrong";
  ctx: EngineTuneContext;
  stoppedEngine: StoppedEngineKind;
  diff: EnginePreviewDiff;
  proposedLevel?: number;
  winningRule?: SavedFilterRule | null;
  crossCheckPassed?: boolean | null;
  crossCheckCount?: number | null;
}

export interface WebViewSuggestionState {
  ctx: EngineTuneContext;
  message: string;
}

function createEngineTuneStore() {
  let stateByKey = $state<Record<string, EngineTuneStateView>>({});
  let canvasHtmlChapters = $state<Record<string, boolean>>({});
  let pendingLevelConfirm = $state<PendingLevelConfirm | null>(null);
  let canvasWarningCtx = $state<EngineTuneContext | null>(null);
  let reportWrongCtx = $state<EngineTuneContext | null>(null);
  let pickedByTarget = $state<Record<string, PickedElementSample[]>>({});
  let waitingOpen = $state(false);
  let waitingNote = $state("");
  let waitingElapsedSecs = $state(0);
  let waitingPausedForCaptcha = $state(false);
  let previewState = $state<ActivePreviewState | null>(null);
  let webViewSuggestion = $state<WebViewSuggestionState | null>(null);

  let taskGate: TaskGateState = { running: false, activeSeq: 0 };
  let timerHandle: ReturnType<typeof setInterval> | null = null;
  let initialized = false;

  function strings() {
    return getEngineTuneStrings(settingsStore.value.language);
  }

  function stateKey(url: string, kind: EngineTuneKind, mangaId?: number | null): string {
    const base = `${kind}:${url.trim().replace(/\/+$/, "")}`;
    return mangaId && mangaId > 0 ? `${base}:m${mangaId}` : base;
  }

  function startTimer() {
    stopTimer();
    waitingElapsedSecs = 0;
    waitingPausedForCaptcha = false;
    timerHandle = setInterval(() => {
      if (!waitingPausedForCaptcha && waitingOpen) {
        waitingElapsedSecs += 1;
      }
    }, 1000);
  }

  function stopTimer() {
    if (timerHandle !== null) {
      clearInterval(timerHandle);
      timerHandle = null;
    }
  }

  function init() {
    if (initialized || typeof window === "undefined") return;
    initialized = true;
    window.addEventListener("rtmaga:engine-force-stop", (ev: Event) => {
      const detail = (ev as CustomEvent<{ reason?: string }>).detail;
      const reason = detail?.reason ?? "backgrounded";
      if (waitingOpen || taskGate.running) {
        void forceStop(reason);
      } else if (reportWrongCtx || previewState || pendingLevelConfirm || canvasWarningCtx) {
        discardUnconfirmedWork();
      }
    });
    window.addEventListener("rtmaga:canvas-html-only", (ev: Event) => {
      const detail = (ev as CustomEvent<{ url?: string }>).detail;
      if (detail?.url) {
        markChapterAsCanvasHtmlOnly(detail.url);
      }
    });
    void listen<{ chapterUrl?: string; failedCount?: number; savedCount?: number }>(
      "engine-tune-expansion-partial",
      (ev) => {
        const failed = ev.payload?.failedCount ?? 0;
        if (failed > 0) {
          toasts.push(strings().expansionImagesFailed(failed), "error", 5200);
        }
      }
    ).catch(() => {});
    void checkRecoveryNotice();
  }

  async function checkRecoveryNotice() {
    try {
      const recovered = await api.consumeEngineTuneRecoveryNotice();
      if (recovered) {
        toasts.push(strings().recoveryNoticeToast, "info", 4200);
      }
    } catch {}
  }

  function discardUnconfirmedWork() {
    stopTimer();
    waitingOpen = false;
    waitingPausedForCaptcha = false;
    pendingLevelConfirm = null;
    canvasWarningCtx = null;
    reportWrongCtx = null;
    pickedByTarget = {};
    previewState = null;
    webViewSuggestion = null;
  }

  function markChapterAsCanvasHtmlOnly(chapterUrl: string) {
    const key = chapterUrl.trim().replace(/\/+$/, "");
    if (!key) return;
    canvasHtmlChapters = { ...canvasHtmlChapters, [key]: true };
  }

  function isChapterCanvasMode(chapterUrl: string): boolean {
    const key = chapterUrl.trim().replace(/\/+$/, "");
    return Boolean(canvasHtmlChapters[key]);
  }

  async function refreshState(
    url: string,
    kind: EngineTuneKind,
    isCanvas = false,
    mangaId?: number | null
  ) {
    if (!url || !/^https?:\/\//i.test(url)) return null;
    try {
      const view = await api.getEngineTuneState(url, kind, isCanvas, mangaId ?? null);
      stateByKey = { ...stateByKey, [stateKey(url, kind, mangaId)]: view };
      if (view.recoveryStatus) {
        toasts.push(strings().recoveryNoticeToast, "info", 4200);
      }
      return view;
    } catch {
      return null;
    }
  }

  function getCachedState(
    url: string,
    kind: EngineTuneKind,
    mangaId?: number | null
  ): EngineTuneStateView | null {
    return stateByKey[stateKey(url, kind, mangaId)] ?? stateByKey[stateKey(url, kind)] ?? null;
  }

  function requestLevelConfirm(
    ctx: EngineTuneContext,
    previousLevel: number,
    proposedLevel: number
  ) {
    const clamped = clampEngineLevel(proposedLevel);
    if (clamped === previousLevel) return;
    const cached = getCachedState(ctx.url, ctx.kind, ctx.mangaId);
    pendingLevelConfirm = {
      ctx,
      previousLevel,
      proposedLevel: clamped,
      stoppedEngine: cached?.stoppedEngine ?? null,
    };
  }

  function cancelLevelConfirm() {
    pendingLevelConfirm = null;
  }

  async function solveCaptchaAndResume(captchaUrl: string): Promise<boolean> {
    const s = strings();
    waitingPausedForCaptcha = true;
    waitingOpen = false;
    await api.setEngineTuneCaptchaPaused("paused").catch(() => {});
    try {
      const reply = await api.solveHostChallenge(captchaUrl, s.cancelBtn, s.doneBtn);
      if (reply.cancelled || reply.timedOut || reply.webviewError || !reply.verified) {
        return false;
      }
      await api.confirmHostChallenge(captchaUrl, reply.finalUrl, reply.userAgent, 7200).catch(() => {});
      return true;
    } catch {
      return false;
    } finally {
      await api.setEngineTuneCaptchaPaused("running").catch(() => {});
      waitingPausedForCaptcha = false;
    }
  }

  async function proceedLevelConfirm(afterCaptcha = false) {
    const req = pendingLevelConfirm;
    if (!req) return;
    const gate = tryBeginSingleTask(taskGate);
    if (!gate.accepted) return;
    taskGate = gate.next;
    const seq = gate.seq;
    const s = strings();

    if (!afterCaptcha) {
      pendingLevelConfirm = null;
    }
    waitingNote =
      req.ctx.kind === "manga"
        ? s.mangaScopeWarning
        : req.ctx.kind === "chapter"
          ? s.chapterScopeWarning
          : s.sourceScopeWarning;
    waitingOpen = true;
    if (!afterCaptcha) {
      startTimer();
    }

    try {
      const res = await api.previewEngineLevelChange({
        url: req.ctx.url,
        kind: req.ctx.kind,
        targetLevel: req.proposedLevel,
        isCanvas: req.ctx.isCanvas,
        stoppedEngine: req.stoppedEngine,
        mangaId: req.ctx.mangaId ?? null,
        afterCaptcha,
      });
      if (isLateResult(taskGate, seq)) return;

      if (res.status === "captcha_required" && res.captchaUrl && !afterCaptcha) {
        taskGate = { ...taskGate, running: false };
        const solved = await solveCaptchaAndResume(res.captchaUrl);
        if (!solved) {
          stopTimer();
          webViewSuggestion = { ctx: req.ctx, message: s.captchaStillBlocked };
          return;
        }
        pendingLevelConfirm = req;
        await proceedLevelConfirm(true);
        return;
      }

      stopTimer();
      waitingOpen = false;
      taskGate = { ...taskGate, running: false };

      if (res.status === "captcha_blocked") {
        webViewSuggestion = { ctx: req.ctx, message: s.captchaStillBlocked };
        return;
      }
      if (res.status === "force_stopped" || res.status === "busy") {
        if (res.status === "force_stopped") {
          toasts.push(
            `${s.forceStoppedPrefix} ${formatForceStopReason(res.errorReason, s)}`,
            "error",
            4200
          );
        }
        return;
      }
      previewState = {
        mode: "level",
        ctx: req.ctx,
        stoppedEngine: res.stoppedEngine,
        diff: res.diff,
        proposedLevel: res.proposedLevel,
      };
    } catch {
      if (!isLateResult(taskGate, seq)) {
        stopTimer();
        waitingOpen = false;
        taskGate = { ...taskGate, running: false };
        toasts.push(`${s.forceStoppedPrefix} ${s.reasonNetworkLost}`, "error", 3800);
      }
    }
  }

  async function savePinnedEngine(ctx: EngineTuneContext) {
    if (!ctx.mangaId || ctx.mangaId <= 0) return;
    const cached = getCachedState(ctx.url, ctx.kind, ctx.mangaId);
    try {
      const next = await api.saveMangaPinnedEngine({
        url: ctx.url,
        kind: ctx.kind,
        mangaId: ctx.mangaId,
        isCanvas: ctx.isCanvas,
        stoppedEngine: cached?.stoppedEngine ?? null,
      });
      stateByKey = { ...stateByKey, [stateKey(ctx.url, ctx.kind, ctx.mangaId)]: next };
      toasts.push(strings().savedFilterToast, "success", 2800);
    } catch {}
  }

  async function undoLevel(ctx: EngineTuneContext) {
    const wasPinned = Boolean(getCachedState(ctx.url, ctx.kind, ctx.mangaId)?.pinnedEngine);
    try {
      const next = await api.undoEngineLevelChange({
        url: ctx.url,
        kind: ctx.kind,
        isCanvas: ctx.isCanvas,
        mangaId: ctx.mangaId ?? null,
        chapterUrl: ctx.chapterUrl ?? null,
      });
      stateByKey = { ...stateByKey, [stateKey(ctx.url, ctx.kind, ctx.mangaId)]: next };
      if (wasPinned && !next.pinnedEngine) {
        toasts.push(strings().restoredAllFiltersToast, "info", 2800);
      }
      ctx.onReloadApplied?.();
    } catch {}
  }

  function openReportWrong(ctx: EngineTuneContext) {
    if (ctx.isCanvas) {
      canvasWarningCtx = ctx;
      return;
    }
    reportWrongCtx = ctx;
    pickedByTarget = {};
    void refreshState(ctx.url, ctx.kind, ctx.isCanvas, ctx.mangaId);
  }

  function cancelCanvasReportWarning() {
    canvasWarningCtx = null;
  }

  function continueCanvasReportWarning() {
    const ctx = canvasWarningCtx;
    canvasWarningCtx = null;
    if (!ctx) return;
    reportWrongCtx = ctx;
    pickedByTarget = {};
    void refreshState(ctx.url, ctx.kind, true, ctx.mangaId);
  }

  function closeReportWrong() {
    reportWrongCtx = null;
    pickedByTarget = {};
  }

  function clearPickedTarget(targetKey: string) {
    pickedByTarget = clearPickedTargetSamples(pickedByTarget, targetKey);
  }

  function clearAllPickedTargets() {
    pickedByTarget = {};
  }

  async function pickTarget(targetKey: string) {
    const ctx = reportWrongCtx;
    if (!ctx) return;
    const s = strings();
    const specs = getTargetSpecs(ctx.kind);
    const spec = specs.find((it) => it.key === targetKey);
    if (!spec) return;
    const labelMap = (ctx.kind === "manga" ? s.mangaTargets : s.sourceTargets) as Record<
      string,
      string
    >;
    try {
      const reply = await api.openReportWrongPicker({
        url: ctx.url,
        kind: ctx.kind,
        targetKey,
        labels: {
          targetLabel: labelMap[targetKey] ?? targetKey,
          requiredCount: spec.requiredSamples,
          browseLabel: s.pickerBrowseMode,
          selectLabel: s.pickerSelectMode,
          confirmTitle: s.pickerConfirmTitle,
          confirmOkLabel: s.confirmBtn,
          confirmCancelLabel: s.cancelBtn,
          doneLabel: s.doneBtn,
          cancelLabel: s.cancelBtn,
        },
      });
      if (reply.webviewCrashed) {
        toasts.push(`${s.forceStoppedPrefix} ${s.reasonWebViewCrash}`, "error", 4000);
        return;
      }
      if (!reply.cancelled && reply.samples.length > 0) {
        pickedByTarget = {
          ...pickedByTarget,
          [targetKey]: reply.samples,
        };
      }
    } catch {
      toasts.push(`${s.forceStoppedPrefix} ${s.reasonWebViewCrash}`, "error", 3600);
    }
  }

  async function runReportWrongSearch(afterCaptcha = false) {
    const ctx = reportWrongCtx;
    if (!ctx) return;
    const gate = tryBeginSingleTask(taskGate);
    if (!gate.accepted) return;
    taskGate = gate.next;
    const seq = gate.seq;
    const s = strings();
    const cached = getCachedState(ctx.url, ctx.kind);
    const allSamples: PickedElementSample[] = Object.values(pickedByTarget).flat();

    waitingNote = s.waitTestingFiltersNote;
    waitingOpen = true;
    if (!afterCaptcha) {
      startTimer();
    }

    try {
      const res = await api.runReportWrongFilterSearch({
        url: ctx.url,
        kind: ctx.kind,
        samples: allSamples,
        stoppedEngine: cached?.stoppedEngine ?? null,
        crossCheckUrl: ctx.crossCheckUrl ?? null,
        afterCaptcha,
      });
      if (isLateResult(taskGate, seq)) return;

      if (res.status === "captcha_required" && res.captchaUrl && !afterCaptcha) {
        taskGate = { ...taskGate, running: false };
        const solved = await solveCaptchaAndResume(res.captchaUrl);
        if (!solved) {
          stopTimer();
          webViewSuggestion = { ctx, message: s.captchaStillBlocked };
          return;
        }
        await runReportWrongSearch(true);
        return;
      }

      stopTimer();
      waitingOpen = false;
      taskGate = { ...taskGate, running: false };

      if (res.status === "captcha_blocked") {
        webViewSuggestion = { ctx, message: s.captchaStillBlocked };
        return;
      }
      if (res.status === "force_stopped") {
        toasts.push(
          `${s.forceStoppedPrefix} ${formatForceStopReason(res.errorReason, s)}`,
          "error",
          4200
        );
        return;
      }
      if (!res.matched || res.status === "exhausted") {
        webViewSuggestion = { ctx, message: s.exhaustedSuggestWebView };
        return;
      }
      reportWrongCtx = null;
      previewState = {
        mode: "report_wrong",
        ctx,
        stoppedEngine: res.stoppedEngine,
        diff: res.diff,
        winningRule: res.winningRule,
        crossCheckPassed: res.crossCheckPassed,
        crossCheckCount: res.crossCheckCount,
      };
    } catch {
      if (!isLateResult(taskGate, seq)) {
        stopTimer();
        waitingOpen = false;
        taskGate = { ...taskGate, running: false };
        toasts.push(`${s.forceStoppedPrefix} ${s.reasonNetworkLost}`, "error", 3800);
      }
    }
  }

  async function confirmPreview() {
    const pv = previewState;
    if (!pv) return;
    previewState = null;
    try {
      if (pv.mode === "level" && pv.proposedLevel !== undefined) {
        const next = await api.confirmEngineLevelChange({
          url: pv.ctx.url,
          kind: pv.ctx.kind,
          confirmedLevel: pv.proposedLevel,
          isCanvas: pv.ctx.isCanvas,
          stoppedEngine: pv.stoppedEngine,
          mangaId: pv.ctx.mangaId ?? null,
          chapterUrl: pv.ctx.chapterUrl ?? null,
        });
        stateByKey = { ...stateByKey, [stateKey(pv.ctx.url, pv.ctx.kind, pv.ctx.mangaId)]: next };
        pv.ctx.onReloadApplied?.();
      } else if (pv.mode === "report_wrong" && pv.winningRule) {
        const next = await api.confirmReportWrongRule({
          url: pv.ctx.url,
          kind: pv.ctx.kind,
          filterRule: pv.winningRule,
          isCanvas: pv.ctx.isCanvas,
          stoppedEngine: pv.stoppedEngine,
          mangaId: pv.ctx.mangaId ?? null,
          chapterUrl: pv.ctx.chapterUrl ?? null,
        });
        stateByKey = { ...stateByKey, [stateKey(pv.ctx.url, pv.ctx.kind, pv.ctx.mangaId)]: next };
        pickedByTarget = {};
        pv.ctx.onReloadApplied?.();
      }
    } catch {}
  }

  function cancelPreview() {
    previewState = null;
  }

  async function restorePreviousRule() {
    const ctx = reportWrongCtx;
    if (!ctx) return;
    try {
      const next = await api.restorePreviousEngineRule({
        url: ctx.url,
        kind: ctx.kind,
        mangaId: ctx.mangaId ?? null,
        chapterUrl: ctx.chapterUrl ?? null,
      });
      stateByKey = { ...stateByKey, [stateKey(ctx.url, ctx.kind)]: next };
      reportWrongCtx = null;
      pickedByTarget = {};
      ctx.onReloadApplied?.();
    } catch {}
  }

  async function forceStop(reason = "user_force_stop") {
    taskGate = { running: false, activeSeq: taskGate.activeSeq + 1 };
    stopTimer();
    waitingOpen = false;
    waitingPausedForCaptcha = false;
    pendingLevelConfirm = null;
    previewState = null;
    const s = strings();
    await api.forceStopEngineTune(reason).catch(() => {});
    toasts.push(`${s.forceStoppedPrefix} ${formatForceStopReason(reason, s)}`, "info", 3800);
  }

  function dismissWebViewSuggestion() {
    webViewSuggestion = null;
  }

  async function acceptWebViewSuggestion() {
    const sug = webViewSuggestion;
    webViewSuggestion = null;
    if (!sug) return;
    await fetchFailureStore.openWebViewReaderNow(sug.ctx.url, {
      mangaId: sug.ctx.mangaId ?? undefined,
    });
  }

  return {
    init,
    refreshState,
    getCachedState,
    markChapterAsCanvasHtmlOnly,
    isChapterCanvasMode,
    requestLevelConfirm,
    cancelLevelConfirm,
    proceedLevelConfirm,
    savePinnedEngine,
    undoLevel,
    openReportWrong,
    cancelCanvasReportWarning,
    continueCanvasReportWarning,
    closeReportWrong,
    clearPickedTarget,
    clearAllPickedTargets,
    pickTarget,
    runReportWrongSearch,
    confirmPreview,
    cancelPreview,
    restorePreviousRule,
    forceStop,
    dismissWebViewSuggestion,
    acceptWebViewSuggestion,
    discardUnconfirmedWork,
    get pendingLevelConfirm() {
      return pendingLevelConfirm;
    },
    get canvasWarningCtx() {
      return canvasWarningCtx;
    },
    get reportWrongCtx() {
      return reportWrongCtx;
    },
    get pickedByTarget() {
      return pickedByTarget;
    },
    get waitingOpen() {
      return waitingOpen;
    },
    get waitingNote() {
      return waitingNote;
    },
    get waitingElapsedSecs() {
      return waitingElapsedSecs;
    },
    get previewState() {
      return previewState;
    },
    get webViewSuggestion() {
      return webViewSuggestion;
    },
  };
}

export const engineTuneStore = createEngineTuneStore();
