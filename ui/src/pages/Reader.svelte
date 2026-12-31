<script module lang="ts">
  let _reqSeq = 1;
  const nextChapterRequestId = () => _reqSeq++;
</script><script lang="ts">
  import {
    AlertTriangle,
    Bug,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Copy,
    Download,
    ExternalLink,
    Globe,
    Image as ImageIcon,
    Languages,
    Loader2,
    LogOut,
    Monitor,
    Moon,
    MoreHorizontal,
    PanelLeft,
    PanelRight,
    RotateCcw,
    RotateCw,
    Search,
    ShieldCheck,
    Smartphone,
    Sun,
    X,
  } from "lucide-svelte";
  import CollapsiblePanel from "../lib/components/CollapsiblePanel.svelte";
  import EngineLevelRoller from "../lib/components/EngineLevelRoller.svelte";
  import { getEngineTuneStrings } from "../lib/engineTuneStrings";
  import { engineTuneStore } from "../lib/stores/engineTune.svelte";
  import { flushSync, tick, untrack } from "svelte";
  import {
    api,
    formatAppError,
    isChapterAccessLocked,
    isPaywallAppError,
  } from "../lib/api";
  import { fetchFailureStore } from "../lib/stores/fetchFailure.svelte";
  const isChapterCancellation = (e: unknown) => String(e).includes("CANCELLED");
  const isStaleChapterLoad = (seq: number, active: number, signal?: AbortSignal) =>
    seq !== active || Boolean(signal?.aborted);
  const shouldIgnoreChapterLoadFailure = (
    seq: number,
    active: number,
    signal: AbortSignal,
    err: unknown
  ) => seq !== active || signal.aborted || isChapterCancellation(err);
  import GlassSheet from "../lib/components/GlassSheet.svelte";
  import GlassTopBar from "../lib/components/GlassTopBar.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import NavFab from "../lib/components/NavFab.svelte";
  import PageImage from "../lib/components/PageImage.svelte";
  import RangeSlider from "../lib/components/RangeSlider.svelte";
  import ReaderErrorCard from "../lib/components/ReaderErrorCard.svelte";
  import ReaderTranslatePopover from "../lib/components/ReaderTranslatePopover.svelte";
  import SquishSwitch from "../lib/components/SquishSwitch.svelte";
  import {
    backdropFade,
    collapseReveal,
    createOverlayGuard,
    glassMenu,
    prefersReducedMotion,
    pressable,
    springSegmentedPill,
    viewReveal,
  } from "../lib/motion";
  import {
    captureIntraPageFocalRatio,
    clampZoomPan,
    computeAnchoredVerticalScrollTop,
    computeFocusedZoom,
    computePageLoadMode,
    computeResponsiveVerticalMarginPx,
    computeVerticalSpeedMultiplier,
    createRafReadWriteBatcher,
    detectWebtoonFromDimensions,
    type PageDimensionSample,
    type RectBox,
  } from "../lib/readerLayout";
  import {
    computeScrollDecayLambda,
    computeVerticalDynamicDim,
    createVerticalSmoothScroller,
    normalizeWheelDelta,
  } from "../lib/smoothReaderScroll";
  import {
    SmoothScroller,
    edgeGesture,
    edgeHoldGestureEnabled,
    edgeScrollEnabled,
    pauseOnUserInput,
    scrollSpeed,
    stopOnUserInput,
  } from "../lib/edgeScroll";
  import {
    AI_RAM_ADVISORY_DELAY_MS,
    shouldPromptAiRamExit,
  } from "../lib/aiTranslateHelpers";
  import { aiTranslateStore } from "../lib/stores/aiTranslate.svelte";
  import { coverCache } from "../lib/stores/coverCache.svelte";
  import { deviceEnv } from "../lib/stores/deviceEnv.svelte";
  import { extractionJobsStore } from "../lib/stores/extractionJobs.svelte";
  import { feedbackDraft } from "../lib/stores/feedbackDraft.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { readingNotificationStore } from "../lib/stores/readingNotification.svelte";
  import { router } from "../lib/stores/router.svelte";
  import {
    applyBatterySaverMode,
    getPreferredBatterySaverFpsMode,
    isBatterySaverActive,
  } from "../lib/batterySaver";
  import { normalizeReaderSettings, settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import type {
    ChapterAccessState,
    ChapterView,
    FormattedAppError,
    MangaView,
    OneHandedMode,
    ReaderBg,
    ReaderModeOverride,
    ReaderSettings,
    SettingsSection,
  } from "../lib/types";

  let {
    mangaId,
    chapterUrl,
    initialScrollRatio = 0,
    initialPageIndex = 0,
  }: {
    mangaId: number;
    chapterUrl: string;
    initialScrollRatio?: number;
    initialPageIndex?: number;
  } = $props();

  let manga = $state<MangaView | null>(null);
  let strip = $state<ChapterView[]>([]);
  let activeUrl = $state("");
  let loadingInitial = $state(true);
  let appendingNext = $state(false);
  let appendFailedError = $state<string | null>(null);
  let preparingNextChapterUrl = $state<string | null>(null);
  let offerNextChapterWebView = $state(false);
  let offeredWebViewUrls = new Set<string>();
  const APPEND_RETRY_COOLDOWN_MS = 6000;
  const appendRetryCooldownUntil = new Map<string, number>();
  let preparingNextTimer: number | null = null;
  let reportedFinishedChapterUrls = new Set<string>();
  let lastWindowKey = "";
  const verifyingBlocked = $derived(fetchFailureStore.busy);
  let errorState = $state<FormattedAppError | null>(null);
  let toolbarVisible = $state(true);
  let quickSettingsOpen = $state(false);
  let openQuickCat = $state<"layout" | "display" | "controls" | null>(null);
  let readerMenuOpen = $state(false);
  let translatePopoverOpen = $state(false);
  let chapterJumpOpen = $state(false);
  let aiRamAdvisory = $state<{ targetUrl: string; mode: "append" | "jump" } | null>(null);
  let aiRamPromptDismissedUrls = new Set<string>();
  let aiRamAdvisoryTimer: number | null = null;
  let aiRamScheduledTargetUrl: string | null = null;
  let lastKeepScreenOn: boolean | null = null;
  let lastAiTranslatePrefetchChapter = "";
  let chapterJumpQuery = $state("");
  let imageMenuTarget = $state<{
    token: string;
    pageIndex: number;
    chapterUrl: string;
    clientX: number;
    clientY: number;
    isContextMenu: boolean;
  } | null>(null);
  let imageActionBusy = $state<"download" | "cover" | "bake" | null>(null);
  const popoverGuard = createOverlayGuard(160);
  const isCompactMobile = $derived(deviceEnv.layoutTier === "compact");

  function closeReaderOverlays() {
    if (!popoverGuard.canAct()) return;
    popoverGuard.lock(140);
    chapterJumpOpen = false;
    quickSettingsOpen = false;
    openQuickCat = null;
    readerMenuOpen = false;
    translatePopoverOpen = false;
    imageMenuTarget = null;
  }
  let showScrollTopBtn = $state(false);
  let chapterDetectedLayout = $state<"manga" | "webtoon" | null>(null);

  const ZOOM_TARGET_SCALE = 2.0;
  const ZOOM_MAX_SCALE = 3.0;
  const ZOOM_RESET_THRESHOLD = 1.05;
  const ZOOM_ANIM_MS = 230;
  let zoomScale = $state(1);
  let zoomTx = $state(0);
  let zoomTy = $state(0);
  let zoomPanning = $state(false);
  let zoomPinching = $state(false);
  let zoomSuppressTransition = $state(false);
  let zoomContentRect: RectBox | null = null;
  let zoomOriginLeft = 0;
  let zoomOriginTop = 0;
  let zoomTransitionLockUntil = 0;
  let verticalZoomExtraBottomPx = $state(0);
  let zoomAnimating = $state(false);
  let pendingVerticalZoomCommit: {
    targetScale: number;
    targetScrollTop: number;
    extraBottomPx: number;
  } | null = null;
  let verticalZoomCommitTimer: number | null = null;

  let verticalChapterTransitionKey = $state(0);
  const pageDimOpacityCache = new WeakMap<HTMLElement, number>();
  const pageDimScrimCache = new WeakMap<HTMLElement, HTMLElement>();
  const activeDimScrims = new Set<HTMLElement>();
  const frameBatcher = createRafReadWriteBatcher();
  let zoomTransitionRestoreRaf: number | null = null;
  let initialScrollVerifyRaf: number | null = null;
  let appendAdjustRaf: number | null = null;
  let pinchPointers = new Map<number, { x: number; y: number }>();
  let pinchSource: "none" | "touch" | "pointer" = "none";
  let pinchStartDist = 0;
  let pinchStartScale = 1;
  let pinchStartTx = 0;
  let pinchStartTy = 0;
  let pinchAnchorContentX = 0;
  let pinchAnchorDocY = 0;
  let pinchBaseDocHeight = 0;

  let focusedPageIdx = $state(0);

  let scrollEl = $state<HTMLDivElement | null>(null);
  let verticalContentEl = $state<HTMLDivElement | null>(null);
  let lastScrollOffset = 0;
  let downwardScrollAccum = 0;
  let prefetched = new Map<string, ChapterView>();
  let prefetchingUrls = new Set<string>();
  let prefetchFailedUntil = new Map<string, number>();
  let chapterLoadController: AbortController | null = null;
  let activeChapterRequestId = 0;
  let inFlightPrimaryChapterKey: string | null = null;
  let purgedChapterUrls = new Set<string>();
  let saveTimer: number | null = null;
  let imageLoadFocusTimer: number | null = null;
  let lastNotifEmitAt = 0;
  let lastNotifEmitUrl = "";
  let mangaSettingsSaveTimer: number | null = null;
  let pendingMangaSettings: { id: number; settings: ReaderSettings } | null = null;
  interface ResizeAnchorSnapshot {
    chapterUrl: string;
    pageIdx: number;
    intraPageRatio: number;
    viewportAnchorFraction: number;
    atVeryTop: boolean;
  }
  const RESIZE_SETTLE_MS = 180;
  let resizeAnchorActive = $state(false);
  let lastStableAnchor: ResizeAnchorSnapshot | null = null;
  let lockedResizeAnchor: ResizeAnchorSnapshot | null = null;
  let resizeSettleTimer: number | null = null;

  let singleTapTimer: number | null = null;
  let zoomFocusSettleTimer: number | null = null;
  let lastTapAt = 0;
  let lastTapX = 0;
  let lastTapY = 0;
  let pointerDownX = 0;
  let pointerDownY = 0;
  let pointerDownAt = 0;
  let activePointerId: number | null = null;
  let activeViewportPointers = new Set<number>();
  let longPressTimer: number | null = null;
  let longPressPointerId: number | null = null;
  let longPressStartX = 0;
  let longPressStartY = 0;
  let suppressNextClickUntil = 0;
  let panStartX = 0;
  let panStartY = 0;
  let panOriginTx = 0;
  let panOriginTy = 0;
  let panOriginScrollTop = 0;
  let didPanDrag = false;
  let lastViewportW = typeof window !== "undefined" ? window.innerWidth : 0;
  let lastViewportH = typeof window !== "undefined" ? window.innerHeight : 0;

  let pendingProgress: {
    mangaId: number;
    url: string;
    name: string;
    ratio: number;
    pageIndex: number;
  } | null = null;
  let restoreTimer: number | null = null;
  let markedReadSet = new Set<string>();
  let dimensionSamples = new Map<number, PageDimensionSample>();
  let webtoonDecidedForChapter = false;
  let restoredInitialScroll = false;
  let isUserScrollingBeforeRestore = false;
  let suppressAutoHideUntil = 0;
  let scrubbing = false;
  let closingReader = false;
  let loadGeneration = 0;

  function normUrl(u: string): string {
    return u.endsWith("/") ? u.slice(0, -1) : u;
  }

  function cloneReaderSettings(rs: ReaderSettings): ReaderSettings {
    const safe = normalizeReaderSettings(rs, settingsStore.value.reader);
    return {
      ...safe,
      width: { ...safe.width },
      vertical: { ...safe.vertical },
      behavior: { ...safe.behavior },
    };
  }

  function flushPendingMangaSettings() {
    if (mangaSettingsSaveTimer !== null) {
      window.clearTimeout(mangaSettingsSaveTimer);
      mangaSettingsSaveTimer = null;
    }
    if (!pendingMangaSettings) return;
    const snap = pendingMangaSettings;
    pendingMangaSettings = null;
    void api.setMangaReaderSettings(snap.id, snap.settings).catch(() => {});
  }

  function updateMangaReaderSettings(
    mutator: (draft: ReaderSettings) => void,
    debounceMs = 0
  ) {
    const base = cloneReaderSettings(manga?.readerSettings ?? settingsStore.value.reader);
    if (!manga?.readerSettings && isAutoWebtoonActive) {
      base.vertical.noGapMode = true;
    }
    mutator(base);
    if (manga) {
      manga = {
        ...manga,
        readerSettings: base,
        readerModeOverride: null,
      };
    }
    pendingMangaSettings = { id: mangaId, settings: base };
    if (mangaSettingsSaveTimer !== null) {
      window.clearTimeout(mangaSettingsSaveTimer);
      mangaSettingsSaveTimer = null;
    }
    if (debounceMs > 0) {
      mangaSettingsSaveTimer = window.setTimeout(() => {
        flushPendingMangaSettings();
      }, debounceMs);
    } else {
      flushPendingMangaSettings();
    }
  }

  async function resetMangaReaderSettingsToGlobal() {
    if (mangaSettingsSaveTimer !== null) {
      window.clearTimeout(mangaSettingsSaveTimer);
      mangaSettingsSaveTimer = null;
    }
    pendingMangaSettings = null;
    if (manga) {
      manga = { ...manga, readerSettings: null, readerModeOverride: null };
    }
    try {
      await api.setMangaReaderSettings(mangaId, null);
      toasts.push(t.toastMangaSettingsReset, "info", 2200);
    } catch {
    }
  }

  function purgeFinishedChapterCache(url: string) {
    const norm = normUrl(url);
    if (!norm || purgedChapterUrls.has(norm)) return;
    purgedChapterUrls.add(norm);
    void api.purgeChapterPageCache(mangaId, url).catch(() => {});
  }

  const hasCustomMangaSettings = $derived(Boolean(manga?.readerSettings));
  const readerSettings = $derived<ReaderSettings>(
    normalizeReaderSettings(manga?.readerSettings, settingsStore.value.reader)
  );
  const vCfg = $derived(readerSettings.vertical);
  const behavior = $derived(readerSettings.behavior);
  const a11y = $derived(settingsStore.value.accessibility);
  const oneHandedMode = $derived(deviceEnv.isMobile ? a11y.oneHandedMode : "default");
  const t = $derived(settingsStore.t);

  const effectiveOverride = $derived<ReaderModeOverride>(
    hasCustomMangaSettings ? null : (manga?.readerModeOverride ?? null)
  );

  const effectiveDetectedLayout = $derived.by<"manga" | "webtoon" | null>(() => {
    if (hasCustomMangaSettings || effectiveOverride !== null || !readerSettings.autoWebtoonDetect) {
      return null;
    }
    if (chapterDetectedLayout) return chapterDetectedLayout;
    if (manga?.detectedLayout === "webtoon" || manga?.detectedLayout === "manga") {
      return manga.detectedLayout;
    }
    if (manga?.detectedWebtoon) return "webtoon";
    return null;
  });

  const isAutoWebtoonActive = $derived(effectiveDetectedLayout === "webtoon");
  const isAutoMangaActive = $derived(effectiveDetectedLayout === "manga");

  const effectiveNoGap = $derived(isAutoWebtoonActive || vCfg.noGapMode);

  const effectiveVerticalGapPx = $derived(effectiveNoGap ? 0 : vCfg.pageGapPx);
  const effectiveVerticalMarginPx = $derived(
    computeResponsiveVerticalMarginPx(behavior.verticalMarginPx, deviceEnv.viewportWidth)
  );

  const activeChapter = $derived(
    strip.find((c) => normUrl(c.url) === normUrl(activeUrl)) ?? strip[strip.length - 1] ?? null
  );
  const activeChapterRef = $derived(
    manga?.chapters.find((c) => normUrl(c.url) === normUrl(activeUrl || chapterUrl)) ?? null
  );
  const activeChapterIndex = $derived.by(() => {
    if (!activeChapter || !manga?.chapters.length) return -1;
    const norm = normUrl(activeChapter.url);
    return manga.chapters.findIndex((c) => normUrl(c.url) === norm);
  });
  const lockedChapterInfo = $derived.by<{
    accessState: ChapterAccessState;
    chapterName: string;
    chapterUrl: string;
    waitFreeAt: string | null;
    lockReason: string | null;
    prevFreeUrl: string | null;
    nextFreeUrl: string | null;
    prevFreeLabel: string | null;
    nextFreeLabel: string | null;
  } | null>(() => {
    const findNeighborFree = (targetUrl: string) => {
      if (!manga || manga.chapters.length === 0) {
        return {
          prevFreeUrl: null,
          nextFreeUrl: null,
          prevFreeLabel: null,
          nextFreeLabel: null,
        };
      }
      const idx = manga.chapters.findIndex((c) => normUrl(c.url) === normUrl(targetUrl));
      if (idx < 0) {
        const anyFree = manga.chapters.find((c) => (c.accessState ?? "free") === "free");
        return {
          prevFreeUrl: null,
          nextFreeUrl: anyFree?.url ?? null,
          prevFreeLabel: null,
          nextFreeLabel: anyFree?.name ?? null,
        };
      }
      let prevFree: (typeof manga.chapters)[number] | null = null;
      for (let i = idx - 1; i >= 0; i -= 1) {
        if ((manga.chapters[i].accessState ?? "free") === "free") {
          prevFree = manga.chapters[i];
          break;
        }
      }
      let nextFree: (typeof manga.chapters)[number] | null = null;
      for (let i = idx + 1; i < manga.chapters.length; i += 1) {
        if ((manga.chapters[i].accessState ?? "free") === "free") {
          nextFree = manga.chapters[i];
          break;
        }
      }
      return {
        prevFreeUrl: prevFree?.url ?? null,
        nextFreeUrl: nextFree?.url ?? null,
        prevFreeLabel: prevFree?.name ?? null,
        nextFreeLabel: nextFree?.name ?? null,
      };
    };

    const lookupLabel = (u: string | null) =>
      u && manga ? (manga.chapters.find((c) => normUrl(c.url) === normUrl(u))?.name ?? null) : null;

    if (activeChapter && isChapterAccessLocked(activeChapter)) {
      const fallback = findNeighborFree(activeChapter.url);
      const prevFreeUrl = activeChapter.prevFree ?? fallback.prevFreeUrl;
      const nextFreeUrl = activeChapter.nextFree ?? fallback.nextFreeUrl;
      return {
        accessState: activeChapter.accessState,
        chapterName: activeChapter.name || activeChapterRef?.name || "",
        chapterUrl: activeChapter.url,
        waitFreeAt: activeChapter.waitFreeAt ?? activeChapterRef?.waitFreeAt ?? null,
        lockReason: activeChapter.lockReason ?? null,
        prevFreeUrl,
        nextFreeUrl,
        prevFreeLabel: lookupLabel(prevFreeUrl) ?? fallback.prevFreeLabel,
        nextFreeLabel: lookupLabel(nextFreeUrl) ?? fallback.nextFreeLabel,
      };
    }

    if (errorState && isPaywallAppError(errorState)) {
      const target = errorState.externalUrl || chapterUrl;
      const fallback = findNeighborFree(target);
      const inferredState: ChapterAccessState =
        activeChapterRef?.accessState === "wait_free" ? "wait_free" : "locked";
      return {
        accessState: inferredState,
        chapterName: activeChapterRef?.name ?? "",
        chapterUrl: target,
        waitFreeAt: activeChapterRef?.waitFreeAt ?? null,
        lockReason: errorState.detail || errorState.title || null,
        prevFreeUrl: fallback.prevFreeUrl,
        nextFreeUrl: fallback.nextFreeUrl,
        prevFreeLabel: fallback.prevFreeLabel,
        nextFreeLabel: fallback.nextFreeLabel,
      };
    }

    return null;
  });

  const lastChapter = $derived(strip[strip.length - 1] ?? null);
  const totalPages = $derived(activeChapter?.images.length ?? 0);

  const verticalScroller = createVerticalSmoothScroller({
    getPosition: () => scrollEl?.scrollTop ?? 0,
    getBounds: () => ({
      min: 0,
      max: scrollEl ? Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight) : 0,
    }),
    applyPosition: (pos) => {
      if (scrollEl) {
        scrollEl.scrollTop = pos;
        if (!resizeAnchorActive && !loadingInitial && Date.now() >= zoomTransitionLockUntil) {
          scheduleFocusUpdate();
        }
      }
    },
    isReducedMotion: () => prefersReducedMotion(),
    isBlocked: () =>
      resizeAnchorActive ||
      loadingInitial ||
      zoomPinching ||
      zoomPanning ||
      Boolean(pendingVerticalZoomCommit),
    onSettled: () => {
      scheduleFocusUpdate();
    },
  });

  const edgeEngine = new SmoothScroller(() => scrollEl);
  const edgeGestureEngine = new SmoothScroller(() => scrollEl);
  let edgeHold = $state({ holding: false, speed: 0 });
  let handsFreeSpeed = 120;
  let pageVisible = $state(
    typeof document === "undefined" ? true : document.visibilityState !== "hidden"
  );

  $effect(() => {
    handsFreeSpeed = Math.max(20, Math.min(600, $scrollSpeed));
  });

  $effect(() => {
    if (typeof document === "undefined") return;
    const onVis = () => {
      pageVisible = document.visibilityState !== "hidden";
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      document.removeEventListener("visibilitychange", onVis);
    };
  });

  const handsFreeActive = $derived(
    $edgeScrollEnabled &&
      Boolean(scrollEl) &&
      !loadingInitial &&
      !errorState &&
      !lockedChapterInfo &&
      strip.length > 0 &&
      zoomScale <= 1.01 &&
      !zoomPinching &&
      !zoomPanning &&
      !scrubbing &&
      !quickSettingsOpen &&
      !chapterJumpOpen &&
      imageMenuTarget === null &&
      !edgeHold.holding &&
      !closingReader &&
      pageVisible
  );

  $effect(() => {
    if (handsFreeActive) {
      edgeEngine.startAutoScroll(() => handsFreeSpeed);
    } else {
      edgeEngine.stop();
    }
  });

  $effect(() => {
    if (!$edgeHoldGestureEnabled || quickSettingsOpen || chapterJumpOpen || zoomScale > 1.01) {
      edgeGestureEngine.stop();
      if (edgeHold.holding) {
        edgeHold = { holding: false, speed: 0 };
      }
    }
  });

  $effect(() => () => {
    edgeEngine.stop();
    edgeGestureEngine.stop();
  });

  function scheduleZoomTransitionRestore() {
    if (zoomTransitionRestoreRaf !== null) {
      window.cancelAnimationFrame(zoomTransitionRestoreRaf);
    }
    zoomTransitionRestoreRaf = window.requestAnimationFrame(() => {
      zoomTransitionRestoreRaf = null;
      zoomSuppressTransition = false;
    });
  }

  const filteredJumpChapters = $derived(() => {
    if (!manga) return [];
    const q = chapterJumpQuery.trim().toLowerCase();
    const list = q
      ? manga.chapters.filter(
          (c) =>
            c.name.toLowerCase().includes(q) ||
            (c.number !== null && String(c.number).includes(q))
        )
      : manga.chapters;
    return [...list].reverse();
  });

  const readerBackdrop = $derived(() => {
    if (loadingInitial || Boolean(errorState) || Boolean(lockedChapterInfo)) {
      return "var(--bg)";
    }
    const bg: ReaderBg = readerSettings.readerBg;
    if (bg === "dark") return "#0a0a0a";
    if (bg === "light") return "#ededed";
    return "var(--bg)";
  });

  const zoomTransitionCss = $derived(
    zoomPanning || zoomPinching || zoomSuppressTransition
      ? "none"
      : `transform ${ZOOM_ANIM_MS}ms cubic-bezier(0.22, 1, 0.36, 1)`
  );

  const verticalZoomActive = $derived(
    zoomScale > 1.005 ||
      Math.abs(zoomTx) > 0.5 ||
      Math.abs(zoomTy) > 0.5 ||
      zoomPinching ||
      zoomPanning ||
      zoomAnimating
  );

  const verticalZoomStyle = $derived(
    verticalZoomActive
      ? `transform: translate3d(${zoomTx}px, ${zoomTy}px, 0) scale(${zoomScale}); transform-origin: 0 0; will-change: transform; transition: ${zoomTransitionCss};`
      : ""
  );

  function clearPendingVerticalZoomCommit() {
    if (verticalZoomCommitTimer !== null) {
      window.clearTimeout(verticalZoomCommitTimer);
      verticalZoomCommitTimer = null;
    }
    pendingVerticalZoomCommit = null;
    zoomAnimating = false;
  }

  function commitPendingVerticalZoom() {
    const pending = pendingVerticalZoomCommit;
    clearPendingVerticalZoomCommit();
    if (!pending || !scrollEl) return;
    flushSync(() => {
      zoomSuppressTransition = true;
      verticalZoomExtraBottomPx = pending.extraBottomPx;
      zoomScale = pending.targetScale;
      zoomTy = 0;
      if (pending.targetScale <= 1.01) {
        zoomTx = 0;
        zoomContentRect = null;
        zoomOriginLeft = 0;
        zoomOriginTop = 0;
      }
    });
    const maxTop = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
    const clampedTop = Math.max(0, Math.min(maxTop, pending.targetScrollTop));
    scrollEl.scrollTop = clampedTop;
    lastScrollOffset = clampedTop;
    scheduleZoomTransitionRestore();
  }

  function animateVerticalZoomTo(
    targetScale: number,
    targetTx: number,
    desiredScrollTop: number,
    baseDocHeight: number
  ) {
    if (!scrollEl) return;
    cancelVerticalSmoothScroll();
    commitPendingVerticalZoom();

    const st0 = scrollEl.scrollTop;
    const nextExtraBottom =
      targetScale > 1.01 ? Math.max(0, Math.round(baseDocHeight * (targetScale - 1))) : 0;
    const estimatedScrollHeight = Math.max(
      scrollEl.clientHeight,
      baseDocHeight + 112 + nextExtraBottom
    );
    const targetMaxTop = Math.max(0, estimatedScrollHeight - scrollEl.clientHeight);
    const st1 = Math.max(0, Math.min(targetMaxTop, Math.round(desiredScrollTop)));

    const visualTy = st0 - st1;

    zoomTransitionLockUntil = Date.now() + ZOOM_ANIM_MS + 40;
    suppressAutoHideUntil = Date.now() + ZOOM_ANIM_MS + 120;
    if (zoomFocusSettleTimer !== null) {
      window.clearTimeout(zoomFocusSettleTimer);
      zoomFocusSettleTimer = null;
    }

    pendingVerticalZoomCommit = {
      targetScale,
      targetScrollTop: st1,
      extraBottomPx: nextExtraBottom,
    };
    zoomAnimating = true;

    zoomSuppressTransition = false;
    zoomScale = targetScale;
    zoomTx = targetScale > 1.01 ? targetTx : 0;
    zoomTy = visualTy;

    verticalZoomCommitTimer = window.setTimeout(() => {
      verticalZoomCommitTimer = null;
      commitPendingVerticalZoom();
      zoomTransitionLockUntil = 0;
      updateFocusNow();
    }, ZOOM_ANIM_MS + 20);
  }

  function cancelVerticalSmoothScroll() {
    verticalScroller.cancel();
  }

  function cancelAllSmoothMotion() {
    verticalScroller.cancel();
  }

  function animateVerticalScrollBy(
    deltaPx: number,
    opts: { isTrackpad?: boolean; maxLeadPx?: number } = {}
  ) {
    if (!scrollEl || resizeAnchorActive) return;
    const lambda = computeScrollDecayLambda(behavior.navigationSpeed, opts.isTrackpad ?? false);
    const maxLeadPx = opts.maxLeadPx ?? Math.max(scrollEl.clientHeight * 1.4, 900);
    verticalScroller.scrollBy(deltaPx, {
      lambda,
      maxLeadPx,
      reducedMotion: prefersReducedMotion(),
    });
  }

  function readVerticalBaseDocHeight(fallbackHeight: number): number {
    const raw = verticalContentEl?.offsetHeight ?? fallbackHeight;
    return Math.max(0, raw - verticalZoomExtraBottomPx);
  }

  function resetZoom(anchorClientY?: number, immediate = false) {
    cancelVerticalSmoothScroll();
    commitPendingVerticalZoom();
    const wasZoomed = zoomScale > 1.01;
    const prevScale = zoomScale;
    zoomPanning = false;
    zoomPinching = false;
    pinchPointers.clear();
    pinchSource = "none";
    if (zoomFocusSettleTimer !== null) {
      window.clearTimeout(zoomFocusSettleTimer);
      zoomFocusSettleTimer = null;
    }

    if (wasZoomed && scrollEl) {
      const vpRect = scrollEl.getBoundingClientRect();
      const vy = anchorClientY !== undefined ? anchorClientY - vpRect.top : vpRect.height * 0.5;
      const unscaledDocY = (scrollEl.scrollTop + vy) / Math.max(1, prevScale);
      const targetTop = Math.max(0, Math.round(unscaledDocY - vy));
      const baseHeight = readVerticalBaseDocHeight(scrollEl.scrollHeight);

      if (!immediate) {
        animateVerticalZoomTo(1, 0, targetTop, baseHeight);
        return;
      }

      zoomTransitionLockUntil = Date.now() + 180;
      suppressAutoHideUntil = Date.now() + 260;
      flushSync(() => {
        zoomSuppressTransition = true;
        zoomScale = 1;
        zoomTx = 0;
        zoomTy = 0;
        zoomContentRect = null;
        zoomOriginLeft = 0;
        zoomOriginTop = 0;
        verticalZoomExtraBottomPx = 0;
      });
      if (scrollEl) {
        const maxTop = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
        const clampedTop = Math.max(0, Math.min(maxTop, targetTop));
        scrollEl.scrollTop = clampedTop;
        lastScrollOffset = clampedTop;
      }
      scheduleZoomTransitionRestore();
      zoomFocusSettleTimer = window.setTimeout(() => {
        zoomFocusSettleTimer = null;
        zoomTransitionLockUntil = 0;
        updateFocusNow();
      }, 140);
    } else {
      zoomScale = 1;
      zoomTx = 0;
      zoomTy = 0;
      zoomContentRect = null;
      zoomOriginLeft = 0;
      zoomOriginTop = 0;
      verticalZoomExtraBottomPx = 0;
      zoomTransitionLockUntil = 0;
    }
  }

  function applyKeepScreenOn(enabled: boolean) {
    if (lastKeepScreenOn === enabled) return;
    lastKeepScreenOn = enabled;
    void api.setKeepScreenOn(enabled).catch(() => {
      if (lastKeepScreenOn === enabled) {
        lastKeepScreenOn = null;
      }
    });
  }

  $effect(() => {
    void applyKeepScreenOn(behavior.keepScreenOn);
  });

  $effect(() => {
    const dimOn = vCfg.dimUnfocused;
    const dimLvl = vCfg.dimLevel;
    const count = strip.length;
    const loading = loadingInitial;
    void dimOn;
    void dimLvl;
    void count;
    if (loading || count === 0) return;
    void tick().then(() => {
      if (!resizeAnchorActive) {
        updateFocusNow();
      }
    });
  });

  function handlePageImageLoaded(
    chapUrl: string,
    info: { index: number; width: number; height: number }
  ) {
    if (normUrl(chapUrl) !== normUrl(activeUrl)) return;

    if (
      !webtoonDecidedForChapter &&
      !hasCustomMangaSettings &&
      readerSettings.autoWebtoonDetect &&
      effectiveOverride === null &&
      info.index < 6
    ) {
      dimensionSamples.set(info.index, info);
      if (dimensionSamples.size >= 2) {
        const result = detectWebtoonFromDimensions(Array.from(dimensionSamples.values()));
        if (result.decided && result.detectedLayout) {
          webtoonDecidedForChapter = true;
          if (result.detectedLayout === "webtoon" && effectiveDetectedLayout !== "webtoon") {
            chapterDetectedLayout = "webtoon";
            if (manga) {
              manga = { ...manga, detectedWebtoon: true, detectedLayout: "webtoon" };
            }
            void api.markMangaDetectedWebtoon(mangaId).catch(() => {});
            toasts.push(t.toastWebtoonDetected, "info", 2600);
          } else if (result.detectedLayout === "manga" && !manga?.detectedLayout && !manga?.detectedWebtoon) {
            chapterDetectedLayout = "manga";
            if (manga) {
              manga = { ...manga, detectedWebtoon: false, detectedLayout: "manga" };
            }
            toasts.push(t.a11yToastMangaDetected, "info", 2200);
          }
        }
      }
    }

    scheduleImageLoadFocusUpdate(info.index);
  }

  function scheduleImageLoadFocusUpdate(pageIndex: number) {
    if (!vCfg.dimUnfocused && Math.abs(pageIndex - focusedPageIdx) > 3) {
      return;
    }
    if (imageLoadFocusTimer !== null) return;
    imageLoadFocusTimer = window.setTimeout(() => {
      imageLoadFocusTimer = null;
      scheduleFocusUpdate();
    }, 80);
  }

  interface VerticalPageReadEntry {
    pageKey: string;
    pageIdx: number;
    chapterUrl: string;
    top: number;
    height: number;
    bottom: number;
    scrim: HTMLElement | null;
  }

  interface VerticalFocusReadSnapshot {
    scrollTop: number;
    viewportTop: number;
    viewportHeight: number;
    dimActive: boolean;
    dimLevel: number;
    pages: VerticalPageReadEntry[];
  }

  function getCachedDimScrim(pageEl: HTMLElement): HTMLElement | null {
    const cached = pageDimScrimCache.get(pageEl);
    if (cached && cached.isConnected) return cached;
    const found = pageEl.querySelector<HTMLElement>("[data-page-dim-scrim]");
    if (found) {
      pageDimScrimCache.set(pageEl, found);
    }
    return found;
  }

  function resolvePageElInWrapper(wrapper: Element): HTMLElement | null {
    const first = wrapper.firstElementChild;
    if (first instanceof HTMLElement && first.dataset.pageKey !== undefined) {
      return first;
    }
    return wrapper.querySelector<HTMLElement>("[data-page-key]");
  }

  function collectSectionPagesForFocus(
    sec: HTMLElement,
    bandTop: number,
    bandBottom: number,
    dimActive: boolean,
    out: VerticalPageReadEntry[],
    fallbackEdge: "none" | "first" | "last" = "none"
  ) {
    const chapterUrl = sec.dataset.chapterUrl ?? activeUrl;
    const pagesContainer = sec.querySelector<HTMLElement>("[data-chapter-pages]");
    const wrappers = pagesContainer?.children;
    if (!wrappers || wrappers.length === 0) return;

    const len = wrappers.length;
    const pushAt = (idx: number): DOMRect | null => {
      const pageEl = resolvePageElInWrapper(wrappers[idx]);
      if (!pageEl) return null;
      const r = pageEl.getBoundingClientRect();
      out.push({
        pageKey: pageEl.dataset.pageKey ?? "",
        pageIdx: Number(pageEl.dataset.pageIdx) || 0,
        chapterUrl,
        top: r.top,
        height: r.height,
        bottom: r.bottom,
        scrim: dimActive ? getCachedDimScrim(pageEl) : null,
      });
      return r;
    };

    if (fallbackEdge === "first") {
      const end = Math.min(len, 2);
      for (let i = 0; i < end; i += 1) {
        pushAt(i);
      }
      return;
    }
    if (fallbackEdge === "last") {
      const start = Math.max(0, len - 2);
      for (let i = start; i < len; i += 1) {
        pushAt(i);
      }
      return;
    }

    let start = 0;
    if (len > 6) {
      let lo = 0;
      let hi = len - 1;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        const midEl = resolvePageElInWrapper(wrappers[mid]) ?? wrappers[mid];
        if (midEl.getBoundingClientRect().bottom < bandTop) {
          lo = mid + 1;
        } else {
          hi = mid;
        }
      }
      start = Math.max(0, lo - 1);
    }

    let collectedInSec = 0;
    for (let i = start; i < len; i += 1) {
      const r = pushAt(i);
      if (!r) continue;
      collectedInSec += 1;
      if (r.top > bandBottom && collectedInSec > 0) {
        break;
      }
    }
  }

  function readVerticalFocusSnapshot(
    el: HTMLElement,
    preReadScrollRect?: DOMRect,
    preReadScrollTop?: number,
    preReadSectionEls?: NodeListOf<HTMLElement>
  ): VerticalFocusReadSnapshot {
    const scrollRect = preReadScrollRect ?? el.getBoundingClientRect();
    const scrollTop = preReadScrollTop ?? el.scrollTop;
    const dimActive = vCfg.dimUnfocused && vCfg.dimLevel > 0;
    const dimLevel = vCfg.dimLevel;
    const sectionEls = preReadSectionEls ?? el.querySelectorAll<HTMLElement>("[data-chapter-url]");
    const pages: VerticalPageReadEntry[] = [];
    const bandTop = scrollRect.top - scrollRect.height;
    const bandBottom = scrollRect.bottom + scrollRect.height;

    let nearestSec: HTMLElement | null = null;
    let nearestDist = Number.POSITIVE_INFINITY;
    let nearestEdge: "first" | "last" = "first";

    for (const sec of sectionEls) {
      const secRect = sec.getBoundingClientRect();
      if (secRect.bottom >= bandTop && secRect.top <= bandBottom) {
        collectSectionPagesForFocus(sec, bandTop, bandBottom, dimActive, pages);
      } else {
        const dist =
          secRect.bottom < bandTop ? bandTop - secRect.bottom : secRect.top - bandBottom;
        if (dist < nearestDist) {
          nearestDist = dist;
          nearestSec = sec;
          nearestEdge = secRect.bottom < bandTop ? "last" : "first";
        }
      }
    }

    if (pages.length === 0 && nearestSec) {
      collectSectionPagesForFocus(nearestSec, bandTop, bandBottom, dimActive, pages, nearestEdge);
    }

    return {
      scrollTop,
      viewportTop: scrollRect.top,
      viewportHeight: scrollRect.height,
      dimActive,
      dimLevel,
      pages,
    };
  }

  function applyVerticalFocusSnapshot(snap: VerticalFocusReadSnapshot, targetActiveUrl = activeUrl) {
    const viewportBottom = snap.viewportTop + snap.viewportHeight;
    const centerY = snap.viewportTop + snap.viewportHeight * 0.45;
    const normActive = normUrl(targetActiveUrl);

    let best: VerticalPageReadEntry | null = null;
    let bestScore = Number.NEGATIVE_INFINITY;
    let bestInActive: VerticalPageReadEntry | null = null;
    let bestInActiveScore = Number.NEGATIVE_INFINITY;

    for (const item of snap.pages) {
      const coversCenter = item.top <= centerY && item.bottom >= centerY;
      const visibleOverlap = Math.max(
        0,
        Math.min(item.bottom, viewportBottom) - Math.max(item.top, snap.viewportTop)
      );
      const elCenter = item.top + item.height / 2;
      const dist = Math.abs(elCenter - centerY);
      const score = (coversCenter ? 1_000_000 : 0) + visibleOverlap * 10 - dist * 0.01;
      if (score > bestScore) {
        bestScore = score;
        best = item;
      }
      if (item.chapterUrl && normUrl(item.chapterUrl) === normActive && score > bestInActiveScore) {
        bestInActiveScore = score;
        bestInActive = item;
      }
    }

    const pageForIdx = bestInActive ?? best;
    if (pageForIdx) {
      const rawIdx = pageForIdx.pageIdx;
      focusedPageIdx =
        totalPages > 0 ? Math.max(0, Math.min(totalPages - 1, rawIdx)) : Math.max(0, rawIdx);
      const anchorChap = pageForIdx.chapterUrl || targetActiveUrl;
      if (anchorChap) {
        lastStableAnchor = {
          chapterUrl: anchorChap,
          pageIdx: rawIdx,
          intraPageRatio: captureIntraPageFocalRatio(
            snap.viewportTop,
            snap.viewportHeight,
            pageForIdx.top,
            pageForIdx.height,
            0.45
          ),
          viewportAnchorFraction: 0.45,
          atVeryTop: snap.scrollTop <= 2,
        };
      }
    }

    if (snap.dimActive && snap.viewportHeight > 0) {
      const seenScrims = new Set<HTMLElement>();
      const maxDimOpacity = Number(
        ((Math.max(0, Math.min(100, snap.dimLevel)) / 100) * 0.85).toFixed(4)
      );
      const maxDimCss = maxDimOpacity <= 0.001 ? "0" : maxDimOpacity.toFixed(4);
      for (const item of snap.pages) {
        if (!item.scrim) continue;
        seenScrims.add(item.scrim);
        const dim = computeVerticalDynamicDim({
          pageTop: item.top,
          pageHeight: item.height,
          viewportTop: snap.viewportTop,
          viewportHeight: snap.viewportHeight,
          dimEnabled: true,
          dimLevel: snap.dimLevel,
        });
        const prev = pageDimOpacityCache.get(item.scrim);
        if (prev === undefined || Math.abs(prev - dim.overlayOpacity) >= 0.002) {
          pageDimOpacityCache.set(item.scrim, dim.overlayOpacity);
          item.scrim.style.opacity =
            dim.overlayOpacity <= 0.001 ? "0" : dim.overlayOpacity.toFixed(4);
        }
        if (dim.overlayOpacity < maxDimOpacity - 0.002) {
          activeDimScrims.add(item.scrim);
        } else {
          activeDimScrims.delete(item.scrim);
        }
      }
      for (const scrim of activeDimScrims) {
        if (seenScrims.has(scrim)) continue;
        if (scrim.isConnected) {
          const prev = pageDimOpacityCache.get(scrim);
          if (prev === undefined || Math.abs(prev - maxDimOpacity) >= 0.002) {
            pageDimOpacityCache.set(scrim, maxDimOpacity);
            scrim.style.opacity = maxDimCss;
          }
        }
        activeDimScrims.delete(scrim);
      }
    } else if (activeDimScrims.size > 0) {
      activeDimScrims.clear();
    }
  }

  function updateFocusNow() {
    frameBatcher.cancel("focus");
    if (strip.length === 0 || loadingInitial || resizeAnchorActive) return;
    if (Date.now() < zoomTransitionLockUntil) return;

    if (!scrollEl) return;
    const snap = readVerticalFocusSnapshot(scrollEl);
    applyVerticalFocusSnapshot(snap, activeUrl);
  }

  interface LockedResizeReadSnapshot {
    anchor: ResizeAnchorSnapshot;
    currentScrollTop: number;
    targetTop: number;
    hasPageTarget: boolean;
    zoom: {
      originLeft: number;
      extraBottomPx: number;
      rect: RectBox;
      tx: number;
    } | null;
  }

  function readLockedResizeSnapshot(): LockedResizeReadSnapshot | null {
    if (!scrollEl || !lockedResizeAnchor || loadingInitial || strip.length === 0) return null;
    const anchor = lockedResizeAnchor;

    const vpRect = scrollEl.getBoundingClientRect();
    const currentScrollTop = scrollEl.scrollTop;
    const clientH = scrollEl.clientHeight;
    const scrollH = scrollEl.scrollHeight;

    let zoom: { originLeft: number; extraBottomPx: number; rect: RectBox; tx: number } | null = null;
    let effectiveMaxScrollTop = Math.max(0, scrollH - clientH);
    if (zoomScale > 1.01 && vpRect.width > 0 && vpRect.height > 0) {
      const originLeft = verticalContentEl ? verticalContentEl.offsetLeft : zoomOriginLeft;
      const baseDocHeight = readVerticalBaseDocHeight(vpRect.height) || vpRect.height;
      const extraBottomPx = Math.max(0, Math.round(baseDocHeight * (zoomScale - 1)));
      const rect: RectBox = verticalContentEl
        ? {
            left: 0,
            top: 0,
            width: verticalContentEl.clientWidth || vpRect.width,
            height: verticalContentEl.clientHeight || vpRect.height,
          }
        : { left: 0, top: 0, width: vpRect.width, height: vpRect.height };
      const clamped = clampZoomPan(
        zoomTx,
        0,
        zoomScale,
        vpRect.width,
        vpRect.height,
        rect,
        originLeft,
        0
      );
      zoom = { originLeft, extraBottomPx, rect, tx: clamped.tx };
      effectiveMaxScrollTop = Math.max(
        0,
        scrollH + (extraBottomPx - verticalZoomExtraBottomPx) - clientH
      );
    }

    if (anchor.atVeryTop) {
      return {
        anchor,
        currentScrollTop,
        targetTop: 0,
        hasPageTarget: true,
        zoom,
      };
    }

    const pageEl = scrollEl.querySelector<HTMLElement>(
      `[data-page-key="${CSS.escape(`${anchor.chapterUrl}:${anchor.pageIdx}`)}"]`
    );
    if (!pageEl) {
      return {
        anchor,
        currentScrollTop,
        targetTop: currentScrollTop,
        hasPageTarget: false,
        zoom,
      };
    }

    const pRect = pageEl.getBoundingClientRect();
    const targetTop = computeAnchoredVerticalScrollTop({
      currentScrollTop,
      viewportTop: vpRect.top,
      viewportHeight: clientH,
      maxScrollTop: effectiveMaxScrollTop,
      pageTop: pRect.top,
      pageHeight: pRect.height,
      intraPageRatio: anchor.intraPageRatio,
      viewportAnchorFraction: anchor.viewportAnchorFraction,
      atVeryTop: anchor.atVeryTop,
    });

    return {
      anchor,
      currentScrollTop,
      targetTop,
      hasPageTarget: true,
      zoom,
    };
  }

  function applyLockedResizeSnapshot(snap: LockedResizeReadSnapshot) {
    if (!scrollEl) return;

    if (snap.zoom) {
      zoomOriginLeft = snap.zoom.originLeft;
      zoomOriginTop = 0;
      verticalZoomExtraBottomPx = snap.zoom.extraBottomPx;
      zoomContentRect = snap.zoom.rect;
      zoomTx = snap.zoom.tx;
      zoomTy = 0;
    }

    if (snap.hasPageTarget) {
      if (Math.abs(snap.currentScrollTop - snap.targetTop) >= 1) {
        scrollEl.scrollTop = snap.targetTop;
      }
      lastScrollOffset = snap.targetTop;
      activeUrl = snap.anchor.chapterUrl;
      focusedPageIdx = snap.anchor.pageIdx;
    }
  }

  function applyLockedResizeAnchor() {
    const snap = readLockedResizeSnapshot();
    if (snap) {
      applyLockedResizeSnapshot(snap);
    }
  }

  function finalizeResizeAnchorSession(applyFinalFrame: boolean) {
    if (resizeSettleTimer !== null) {
      window.clearTimeout(resizeSettleTimer);
      resizeSettleTimer = null;
    }
    frameBatcher.cancel("resize-anchor");
    frameBatcher.cancel("post-resize-settle");
    if (!resizeAnchorActive) return;

    if (applyFinalFrame) {
      frameBatcher.schedule(
        "resize-anchor",
        () => (resizeAnchorActive ? readLockedResizeSnapshot() : null),
        (snap) => {
          if (resizeAnchorActive && snap) {
            applyLockedResizeSnapshot(snap);
          }
          resizeAnchorActive = false;
          lockedResizeAnchor = null;
          zoomSuppressTransition = false;
          frameBatcher.schedule(
            "post-resize-settle",
            () => {
              if (strip.length === 0 || loadingInitial || resizeAnchorActive) return null;
              if (!scrollEl) return null;
              const scrollRect = scrollEl.getBoundingClientRect();
              const scrollTop = scrollEl.scrollTop;
              const maxScroll = Math.max(1, scrollEl.scrollHeight - scrollEl.clientHeight);
              const focusSnap =
                Date.now() >= zoomTransitionLockUntil
                  ? readVerticalFocusSnapshot(scrollEl, scrollRect, scrollTop)
                  : null;
              return {
                ratio: Math.min(1, Math.max(0, scrollTop / maxScroll)),
                focusSnap,
              };
            },
            (settle) => {
              if (!settle || resizeAnchorActive) return;
              if (settle.focusSnap) {
                applyVerticalFocusSnapshot(settle.focusSnap, activeUrl);
              }
              captureCurrentProgressNow(!closingReader, settle.ratio);
            }
          );
        }
      );
    } else {
      resizeAnchorActive = false;
      lockedResizeAnchor = null;
      zoomSuppressTransition = false;
      scheduleFocusUpdate();
    }
  }

  function beginOrContinueResizeAnchor(settleDelayMs = RESIZE_SETTLE_MS) {
    if (!scrollEl || loadingInitial || strip.length === 0) return;

    if (!resizeAnchorActive) {
      cancelAllSmoothMotion();
      commitPendingVerticalZoom();
      frameBatcher.cancel("focus");
      frameBatcher.cancel("scroll-frame");
      frameBatcher.cancel("post-resize-settle");

      const stableMatchesStrip =
        lastStableAnchor !== null &&
        strip.some((c) => normUrl(c.url) === normUrl(lastStableAnchor!.chapterUrl));

      if (stableMatchesStrip && lastStableAnchor) {
        lockedResizeAnchor = { ...lastStableAnchor };
      } else {
        let fallbackRatio = 0.45;
        const atTop = scrollEl.scrollTop <= 2;
        if (activeUrl) {
          const curEl = scrollEl.querySelector<HTMLElement>(
            `[data-page-key="${CSS.escape(`${activeUrl}:${focusedPageIdx}`)}"]`
          );
          if (curEl) {
            const sRect = scrollEl.getBoundingClientRect();
            const pRect = curEl.getBoundingClientRect();
            fallbackRatio = captureIntraPageFocalRatio(
              sRect.top,
              sRect.height,
              pRect.top,
              pRect.height,
              0.45
            );
          }
        }
        lockedResizeAnchor = {
          chapterUrl: activeUrl,
          pageIdx: focusedPageIdx,
          intraPageRatio: fallbackRatio,
          viewportAnchorFraction: 0.45,
          atVeryTop: atTop,
        };
      }

      resizeAnchorActive = true;
      if (zoomScale > 1.01) {
        zoomSuppressTransition = true;
      }
    }

    suppressAutoHideUntil = Date.now() + 700;

    frameBatcher.schedule(
      "resize-anchor",
      () => (resizeAnchorActive ? readLockedResizeSnapshot() : null),
      (snap) => {
        if (resizeAnchorActive && snap) {
          applyLockedResizeSnapshot(snap);
        }
      }
    );

    if (resizeSettleTimer !== null) {
      window.clearTimeout(resizeSettleTimer);
    }
    resizeSettleTimer = window.setTimeout(() => {
      resizeSettleTimer = null;
      finalizeResizeAnchorSession(true);
    }, settleDelayMs);
  }

  function scheduleFocusUpdate() {
    if (frameBatcher.hasPending("scroll-frame")) return;
    frameBatcher.schedule(
      "focus",
      () => {
        if (strip.length === 0 || loadingInitial || resizeAnchorActive) return null;
        if (Date.now() < zoomTransitionLockUntil) return null;
        if (!scrollEl) return null;
        return readVerticalFocusSnapshot(scrollEl);
      },
      (snap) => {
        if (!snap || resizeAnchorActive) return;
        applyVerticalFocusSnapshot(snap, activeUrl);
      }
    );
  }

  function computeCurrentChapterRatio(): number {
    if (!scrollEl || !activeChapter) return 0;
    const activeSec = scrollEl.querySelector<HTMLElement>(
      `[data-chapter-url="${CSS.escape(activeChapter.url)}"]`
    );
    if (activeSec) {
      const scaleFactor = zoomScale > 1.01 ? zoomScale : 1;
      const unscaledTop = scrollEl.scrollTop / scaleFactor;
      const unscaledVpH = scrollEl.clientHeight / scaleFactor;
      const secHeight = Math.max(1, activeSec.offsetHeight - unscaledVpH);
      return Math.min(1, Math.max(0, (unscaledTop - activeSec.offsetTop) / secHeight));
    }
    const maxScroll = Math.max(1, scrollEl.scrollHeight - scrollEl.clientHeight);
    return Math.min(1, Math.max(0, scrollEl.scrollTop / maxScroll));
  }

  function emitReadingNotification(
    isActiveReading: boolean,
    forceImmediate = false,
    overrideRatio?: number,
    overridePageIndex?: number
  ) {
    if (
      !activeChapter ||
      loadingInitial ||
      isChapterAccessLocked(activeChapter)
    ) {
      return;
    }
    const chapters = manga?.chapters ?? [];
    const matchedIdx = activeChapterIndex;
    const ratio = overrideRatio ?? computeCurrentChapterRatio();
    const pageIdx = overridePageIndex ?? focusedPageIdx;
    lastNotifEmitAt = Date.now();
    lastNotifEmitUrl = normUrl(activeChapter.url);
    readingNotificationStore.syncProgress(
      {
        mangaId,
        mangaTitle: manga?.title || t.readingFallback,
        coverToken: manga?.coverToken ?? null,
        ageRating: manga?.ageRating ?? null,
        tags: manga?.tags ?? [],
        genres: manga?.genres ?? [],
        chapterUrl: activeChapter.url,
        chapterName: activeChapter.name,
        chapterNumber: activeChapterRef?.number ?? null,
        chapterIndex: matchedIdx >= 0 ? matchedIdx + 1 : null,
        totalChapters: chapters.length > 0 ? chapters.length : null,
        pageIndex: Math.max(0, pageIdx),
        totalPages: activeChapter.images.length,
        progressRatio: ratio,
        nextChapterUrl: activeChapter.next ?? activeChapter.nextFree ?? null,
        isActiveReading,
      },
      forceImmediate
    );
  }

  function flushPendingProgress(keepSessionActive = !closingReader): Promise<void> {
    if (saveTimer !== null) {
      window.clearTimeout(saveTimer);
      saveTimer = null;
    }
    if (pendingProgress) {
      const snap = pendingProgress;
      pendingProgress = null;
      if (keepSessionActive) {
        void api
          .upsertReaderSession(snap.mangaId, snap.url, snap.name, snap.ratio, snap.pageIndex, "vertical")
          .catch(() => {});
      }
      const activeNow =
        keepSessionActive &&
        (typeof document === "undefined" || document.visibilityState !== "hidden");
      emitReadingNotification(activeNow, !activeNow, snap.ratio, snap.pageIndex);
      return api
        .saveProgress(snap.mangaId, snap.url, snap.name, snap.ratio, snap.pageIndex)
        .catch(() => {});
    }
    return Promise.resolve();
  }

  function captureCurrentProgressNow(
    keepSessionActive = !closingReader,
    precomputedRatio?: number
  ) {
    if (!activeChapter || loadingInitial || isChapterAccessLocked(activeChapter)) return;
    let ratio = 0;
    if (precomputedRatio !== undefined && Number.isFinite(precomputedRatio)) {
      ratio = Math.min(1, Math.max(0, precomputedRatio));
    } else if (scrollEl) {
      const maxScroll = Math.max(1, scrollEl.scrollHeight - scrollEl.clientHeight);
      ratio = Math.min(1, Math.max(0, scrollEl.scrollTop / maxScroll));
    }
    pendingProgress = {
      mangaId,
      url: activeChapter.url,
      name: activeChapter.name,
      ratio,
      pageIndex: focusedPageIdx,
    };
    void flushPendingProgress(keepSessionActive);
  }

  function clearPendingTimers(flush = false, keepSessionActive = !closingReader) {
    cancelAllSmoothMotion();
    clearPendingVerticalZoomCommit();
    if (flush) {
      void flushPendingProgress(keepSessionActive);
      flushPendingMangaSettings();
    } else {
      if (saveTimer !== null) {
        window.clearTimeout(saveTimer);
        saveTimer = null;
      }
      pendingProgress = null;
      if (mangaSettingsSaveTimer !== null) {
        window.clearTimeout(mangaSettingsSaveTimer);
        mangaSettingsSaveTimer = null;
      }
    }
    for (const timer of [
      restoreTimer,
      singleTapTimer,
      resizeSettleTimer,
      zoomFocusSettleTimer,
      longPressTimer,
      imageLoadFocusTimer,
    ]) {
      if (timer !== null) window.clearTimeout(timer);
    }
    restoreTimer = null;
    singleTapTimer = null;
    resizeSettleTimer = null;
    zoomFocusSettleTimer = null;
    longPressTimer = null;
    imageLoadFocusTimer = null;
    longPressPointerId = null;
    resizeAnchorActive = false;
    lockedResizeAnchor = null;
    frameBatcher.cancelAll();
    for (const raf of [
      zoomTransitionRestoreRaf,
      initialScrollVerifyRaf,
      appendAdjustRaf,
    ]) {
      if (raf !== null) window.cancelAnimationFrame(raf);
    }
    zoomTransitionRestoreRaf = null;
    initialScrollVerifyRaf = null;
    appendAdjustRaf = null;
  }

  function markChapterReadLocalAndRemote(url: string) {
    const norm = normUrl(url);
    if (markedReadSet.has(norm)) return;
    markedReadSet.add(norm);
    if (manga) {
      const match = manga.chapters.find((c) => normUrl(c.url) === norm);
      if (match) match.read = true;
    }
    void api.markRead(mangaId, url).catch(() => {});
  }

  function scrollToStartOfContainer(smooth = false) {
    cancelAllSmoothMotion();
    if (!scrollEl) return;
    if (smooth && !prefersReducedMotion()) {
      verticalScroller.scrollTo(0, {
        lambda: computeScrollDecayLambda(Math.max(6, behavior.navigationSpeed), false),
      });
    } else {
      scrollEl.scrollTop = 0;
      lastScrollOffset = 0;
      showScrollTopBtn = false;
    }
  }

  function seekToPage(pageIndex: number) {
    if (!activeChapter) return;
    cancelVerticalSmoothScroll();
    const clamped = Math.max(0, Math.min(Math.max(0, activeChapter.images.length - 1), pageIndex));
    focusedPageIdx = clamped;
    suppressAutoHideUntil = Date.now() + 450;
    resetZoom();

    if (!scrollEl) return;
    const pageEl = scrollEl.querySelector<HTMLElement>(
      `[data-page-key="${CSS.escape(`${activeChapter.url}:${clamped}`)}"]`
    );
    if (pageEl) {
      pageEl.scrollIntoView({
        behavior: "instant",
        block: "start",
        inline: "center",
      });
      lastScrollOffset = scrollEl.scrollTop;
      updateFocusNow();
      captureCurrentProgressNow();
    }
  }

  function applyScrollRestore(ratio: number, pageIdx: number, targetChapUrl: string) {
    if (!scrollEl) return;
    if (pageIdx > 0) {
      const pageEl = scrollEl.querySelector<HTMLElement>(
        `[data-page-key="${CSS.escape(`${targetChapUrl}:${pageIdx}`)}"]`
      );
      if (pageEl) {
        pageEl.scrollIntoView({ behavior: "instant", block: "start", inline: "center" });
        lastScrollOffset = scrollEl.scrollTop;
        focusedPageIdx = pageIdx;
        return;
      }
    }
    const maxY = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
    const target = Math.round(maxY * ratio);
    scrollEl.scrollTop = target;
    lastScrollOffset = target;
  }

  async function loadInitial(
    targetUrl: string,
    scrollRatio: number,
    pageIndex: number,
    attempt = 0,
    forceReload = false
  ) {
    const primaryKey = `${mangaId}|${targetUrl}`;
    if (!forceReload && attempt === 0 && inFlightPrimaryChapterKey === primaryKey && loadingInitial) {
      return;
    }
    chapterLoadController?.abort();
    const controller = new AbortController();
    chapterLoadController = controller;
    const { signal } = controller;
    const seq = ++loadGeneration;
    const reqId = nextChapterRequestId();
    activeChapterRequestId = reqId;
    inFlightPrimaryChapterKey = primaryKey;
    verticalChapterTransitionKey += 1;
    closingReader = false;
    clearPendingTimers(true);
    resetZoom();
    loadingInitial = true;
    appendingNext = false;
    appendFailedError = null;
    appendRetryCooldownUntil.clear();
    errorState = null;
    strip = [];
    activeUrl = targetUrl;
    focusedPageIdx = Math.max(0, pageIndex);
    prefetchingUrls.clear();
    prefetched.clear();
    prefetchFailedUntil.clear();
    reportedFinishedChapterUrls.clear();
    activeDimScrims.clear();
    lastNotifEmitAt = 0;
    lastNotifEmitUrl = "";
    purgedChapterUrls.clear();
    markedReadSet.clear();
    dimensionSamples.clear();
    webtoonDecidedForChapter = false;
    chapterDetectedLayout = null;
    restoredInitialScroll = false;
    isUserScrollingBeforeRestore = false;
    showScrollTopBtn = false;
    lastScrollOffset = 0;
    lastStableAnchor = null;
    lockedResizeAnchor = null;
    resizeAnchorActive = false;

    scrollToStartOfContainer();

    try {
      const openedWebView = await fetchFailureStore.maybeOpenInWebViewMode(targetUrl, {
        mangaId,
        onTryNormalMode: (finalUrl) => {
          void loadInitial(finalUrl, 0, 0, 0, true);
        },
      });
      if (openedWebView) {
        if (inFlightPrimaryChapterKey === primaryKey) {
          inFlightPrimaryChapterKey = null;
        }
        loadingInitial = false;
        router.goBack();
        return;
      }
      const cachedManga = libraryCache.getMangaDetail(mangaId);
      let mangaData: MangaView | null = cachedManga;
      let chapterData: ChapterView;
      const streamedSlots: Array<string | undefined> = [];
      let hadStreamedPages = false;
      const handleChapterStream = (ev: import("../lib/types").ChapterLoadEvent) => {
        if (signal.aborted || seq !== loadGeneration || ev.event !== "pageReady") return;
        streamedSlots[ev.pageIndex] = ev.imageToken;
        const readyImages: string[] = [];
        for (let i = 0; i < streamedSlots.length; i += 1) {
          const tok = streamedSlots[i];
          if (!tok) break;
          readyImages.push(tok);
        }
        if (readyImages.length === 0) return;
        hadStreamedPages = true;
        const baseChapter: ChapterView = strip[0]?.url === targetUrl
          ? strip[0]
          : {
              url: targetUrl,
              name: cachedManga?.chapters.find((c) => c.url === targetUrl)?.name ?? targetUrl,
              images: [],
              prev: null,
              next: null,
              prevFree: null,
              nextFree: null,
              mangaId,
              accessState: "free",
              waitFreeAt: null,
              scanlationGroup: null,
              lockReason: null,
            };
        strip = [{ ...baseChapter, images: readyImages }];
        activeUrl = targetUrl;
        loadingInitial = false;
      };
      if (cachedManga) {
        manga = cachedManga;
        chapterData = await api.getOfflineChapter(mangaId, targetUrl, false, reqId);
        if (signal.aborted || seq !== loadGeneration) return;
        void api
          .getManga(mangaId)
          .then((fresh) => {
            if (!signal.aborted && seq === loadGeneration) {
              manga = fresh;
              libraryCache.setMangaDetail(fresh);
            }
          })
          .catch(() => {});
      } else {
        [mangaData, chapterData] = await Promise.all([
          api.getManga(mangaId).catch(() => null),
          api.getOfflineChapter(mangaId, targetUrl, false, reqId),
        ]);
        if (signal.aborted || seq !== loadGeneration) return;
        if (mangaData) {
          libraryCache.setMangaDetail(mangaData);
        }
        manga = mangaData;
      }

      strip = [chapterData];
      activeUrl = chapterData.url;
      libraryCache.invalidateSources();
      fetchFailureStore.clearChallengeAttempt(targetUrl);
      loadingInitial = false;
      if (inFlightPrimaryChapterKey === primaryKey) {
        inFlightPrimaryChapterKey = null;
      }

      if (isChapterAccessLocked(chapterData)) {
        toolbarVisible = true;
        downwardScrollAccum = 0;
        restoredInitialScroll = true;
        return;
      }

      await tick();
      if (signal.aborted || seq !== loadGeneration) return;

      if ((pageIndex > 0 || scrollRatio > 0.02) && scrollEl) {
        applyScrollRestore(scrollRatio, pageIndex, chapterData.url);
        updateFocusNow();
        restoreTimer = window.setTimeout(() => {
          restoreTimer = null;
          if (seq === loadGeneration && scrollEl && !isUserScrollingBeforeRestore) {
            applyScrollRestore(scrollRatio, pageIndex, chapterData.url);
          }
          restoredInitialScroll = true;
          updateFocusNow();
        }, 260);
      } else if (hadStreamedPages && lastScrollOffset > 40) {
        restoredInitialScroll = true;
        updateFocusNow();
      } else {
        scrollToStartOfContainer();
        restoredInitialScroll = true;
        updateFocusNow();
        if (initialScrollVerifyRaf !== null) {
          window.cancelAnimationFrame(initialScrollVerifyRaf);
        }
        initialScrollVerifyRaf = window.requestAnimationFrame(() => {
          initialScrollVerifyRaf = null;
          if (seq === loadGeneration && scrollEl && scrollRatio <= 0.02 && lastScrollOffset === 0) {
            scrollToStartOfContainer();
            updateFocusNow();
          }
        });
      }

      void api
        .saveProgress(mangaId, chapterData.url, chapterData.name, scrollRatio, Math.max(0, pageIndex))
        .catch(() => {});
      void api
        .upsertReaderSession(
          mangaId,
          chapterData.url,
          chapterData.name,
          scrollRatio,
          Math.max(0, pageIndex),
          "vertical"
        )
        .catch(() => {});
      emitReadingNotification(true, true, scrollRatio, Math.max(0, pageIndex));

      if (behavior.autoMarkReadOnOpen || chapterData.images.length <= 2) {
        markChapterReadLocalAndRemote(chapterData.url);
      }

      if (
        !hasCustomMangaSettings &&
        effectiveOverride === null &&
        readerSettings.autoWebtoonDetect &&
        !mangaData?.detectedLayout &&
        !mangaData?.detectedWebtoon &&
        chapterData.images.length > 0
      ) {
        const probeTokens = chapterData.images.slice(0, 6);
        void api
          .detectChapterLayout(mangaId, probeTokens)
          .then((verdict) => {
            if (seq !== loadGeneration || !verdict.decided) return;
            if (verdict.layout === "manual_override") {
              webtoonDecidedForChapter = true;
              return;
            }
            webtoonDecidedForChapter = true;
            if (
              (verdict.layout === "webtoon" || verdict.isWebtoon) &&
              !hasCustomMangaSettings &&
              effectiveOverride === null &&
              effectiveDetectedLayout !== "webtoon"
            ) {
              chapterDetectedLayout = "webtoon";
              if (manga) {
                manga = { ...manga, detectedWebtoon: true, detectedLayout: "webtoon" };
              }
              toasts.push(t.toastWebtoonDetected, "info", 2600);
            } else if (
              verdict.layout === "manga" &&
              !hasCustomMangaSettings &&
              effectiveOverride === null &&
              effectiveDetectedLayout !== "manga"
            ) {
              chapterDetectedLayout = "manga";
              if (manga) {
                manga = { ...manga, detectedWebtoon: false, detectedLayout: "manga" };
              }
              toasts.push(t.a11yToastMangaDetected, "info", 2200);
            }
          })
          .catch(() => {
          });
      }
    } catch (err) {
      if (inFlightPrimaryChapterKey === primaryKey) {
        inFlightPrimaryChapterKey = null;
      }
      if (signal.aborted || closingReader || isStaleChapterLoad(seq, loadGeneration)) return;
      if (isChapterCancellation(err) && attempt < 2) {
        if (typeof document !== "undefined" && document.visibilityState === "hidden") {
          await new Promise<void>((resolve) => {
            const onVis = () => {
              if (document.visibilityState === "visible") {
                document.removeEventListener("visibilitychange", onVis);
                resolve();
              }
            };
            signal.addEventListener(
              "abort",
              () => {
                document.removeEventListener("visibilitychange", onVis);
                resolve();
              },
              { once: true }
            );
            document.addEventListener("visibilitychange", onVis);
          });
        } else {
          const delayMs = attempt === 0 ? 150 : 400;
          await new Promise<void>((resolve) => {
            const timer = window.setTimeout(resolve, delayMs);
            signal.addEventListener(
              "abort",
              () => {
                window.clearTimeout(timer);
                resolve();
              },
              { once: true }
            );
          });
        }
        if (signal.aborted || closingReader || isStaleChapterLoad(seq, loadGeneration)) return;
        void loadInitial(targetUrl, scrollRatio, pageIndex, attempt + 1, true);
        return;
      }
      fetchFailureStore.handleFetchError(
        err,
        targetUrl,
        () => {
          void loadInitial(targetUrl, scrollRatio, pageIndex, 0, true);
        },
        { mangaId, explicitRetry: forceReload }
      );
      errorState = formatAppError(err, settingsStore.value.language);
      loadingInitial = false;
    }
  }

  $effect(() => {
    const unregisterBack = router.registerBackInterceptor(() => {
      if (router.current.name !== "reader" || closingReader) {
        return false;
      }
      if (imageMenuTarget !== null) {
        if (!imageActionBusy) imageMenuTarget = null;
        return true;
      }
      if (chapterJumpOpen) {
        chapterJumpOpen = false;
        return true;
      }
      if (quickSettingsOpen) {
        quickSettingsOpen = false;
        openQuickCat = null;
        return true;
      }
      if (readerMenuOpen) {
        readerMenuOpen = false;
        return true;
      }
      if (zoomScale > 1.01) {
        resetZoom();
        return true;
      }
      void exitReader();
      return true;
    });

    const onVisibilityChange = () => {
      const visible = document.visibilityState !== "hidden";
      void api.setReaderForegroundState(visible).catch(() => {});
      if (!visible) {
        captureCurrentProgressNow();
        void applyKeepScreenOn(false);
      } else {
        void applyKeepScreenOn(behavior.keepScreenOn);
        emitReadingNotification(true, true);
        void deviceEnv.reassertImmersive();
      }
    };

    const onWebViewReaderScroll = (ev: Event) => {
      const detail = (ev as CustomEvent<{ mangaId?: number; url?: string; scrollRatio?: number }>).detail;
      if (detail?.mangaId === mangaId && detail.url && typeof detail.scrollRatio === "number") {
        void api.reportReaderScrollRatio(mangaId, detail.url, detail.scrollRatio).catch(() => {});
      }
    };

    void api.setReaderForegroundState(document.visibilityState !== "hidden").catch(() => {});

    const onOrientationChanged = () => {
      lastViewportW = window.innerWidth;
      lastViewportH = window.innerHeight;
      beginOrContinueResizeAnchor(260);
    };

    const onWindowResize = () => {
      const w = window.innerWidth;
      const h = window.innerHeight;
      if (w === lastViewportW && h === lastViewportH) return;
      lastViewportW = w;
      lastViewportH = h;
      beginOrContinueResizeAnchor(RESIZE_SETTLE_MS);
    };

    document.addEventListener("visibilitychange", onVisibilityChange);
    window.addEventListener("rtmaga:webview-reader-scroll", onWebViewReaderScroll);
    window.addEventListener("rtmaga:orientation-changed", onOrientationChanged);
    window.addEventListener("resize", onWindowResize, { passive: true });

    return () => {
      closingReader = true;
      loadGeneration += 1;
      inFlightPrimaryChapterKey = null;
      if (preparingNextTimer !== null) {
        window.clearTimeout(preparingNextTimer);
        preparingNextTimer = null;
      }
      void api.setReaderForegroundState(false).catch(() => {});
      chapterLoadController?.abort();
      chapterLoadController = null;
      void api.cancelMangaDownload(mangaId).catch(() => {});

      prefetchingUrls.clear();
      prefetchFailedUntil.clear();
      captureCurrentProgressNow(false);
      clearPendingTimers(true, false);
      void api.clearReaderSession().catch(() => {});
      void api.purgeMangaPageCache(mangaId).catch(() => {});
      unregisterBack();
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("rtmaga:webview-reader-scroll", onWebViewReaderScroll);
      window.removeEventListener("rtmaga:orientation-changed", onOrientationChanged);
      window.removeEventListener("resize", onWindowResize);
      applyKeepScreenOn(false);
    };
  });

  $effect(() => {
    const el = scrollEl;
    if (!el) return;

    const onTouchStart = (e: TouchEvent) => {
      cancelVerticalSmoothScroll();
      if (e.touches.length < 2) return;
      if (
        loadingInitial ||
        errorState ||
        lockedChapterInfo ||
        quickSettingsOpen ||
        chapterJumpOpen ||
        imageMenuTarget !== null
      ) {
        return;
      }
      const t0 = e.touches[0];
      const t1 = e.touches[1];
      beginPinchZoom("touch", t0.clientX, t0.clientY, t1.clientX, t1.clientY, e.target);
    };

    const onTouchMove = (e: TouchEvent) => {
      if (pinchSource !== "touch") return;
      if (e.touches.length < 2) return;
      if (e.cancelable) e.preventDefault();
      const t0 = e.touches[0];
      const t1 = e.touches[1];
      updatePinchZoom(t0.clientX, t0.clientY, t1.clientX, t1.clientY);
    };

    const onTouchEnd = (e: TouchEvent) => {
      if (pinchSource !== "touch") return;
      if (e.touches.length >= 2) {
        const t0 = e.touches[0];
        const t1 = e.touches[1];
        beginPinchZoom("touch", t0.clientX, t0.clientY, t1.clientX, t1.clientY, e.target);
        return;
      }
      const remaining = e.touches.length === 1 ? e.touches[0] : null;
      endPinchZoom(remaining ? { x: remaining.clientX, y: remaining.clientY } : null);
    };

    el.addEventListener("touchstart", onTouchStart, { passive: true });
    el.addEventListener("touchmove", onTouchMove, { passive: false });
    el.addEventListener("touchend", onTouchEnd, { passive: true });
    el.addEventListener("touchcancel", onTouchEnd, { passive: true });
    return () => {
      el.removeEventListener("touchstart", onTouchStart);
      el.removeEventListener("touchmove", onTouchMove);
      el.removeEventListener("touchend", onTouchEnd);
      el.removeEventListener("touchcancel", onTouchEnd);
    };
  });

  $effect(() => {
    const _id = mangaId;
    const url = chapterUrl;
    const ratio = untrack(() => initialScrollRatio);
    const page = untrack(() => initialPageIndex);
    untrack(() => {
      void _id;
      void loadInitial(url, ratio, page);
    });
    return () => {
      loadGeneration += 1;
      inFlightPrimaryChapterKey = null;
      chapterLoadController?.abort();
      chapterLoadController = null;
      prefetchingUrls.clear();
      prefetchFailedUntil.clear();
      clearPendingTimers(true, !closingReader);
    };
  });

  $effect(() => {
    const el = scrollEl;
    if (!el || typeof ResizeObserver === "undefined") return;
    let lastW = Math.round(el.clientWidth);
    let lastH = Math.round(el.clientHeight);
    const ro = new ResizeObserver((entries) => {
      const box = entries[0]?.contentRect;
      const nextW = Math.round(box?.width ?? el.clientWidth);
      const nextH = Math.round(box?.height ?? el.clientHeight);
      if (nextW === lastW && nextH === lastH) return;
      lastW = nextW;
      lastH = nextH;
      beginOrContinueResizeAnchor(RESIZE_SETTLE_MS);
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
      frameBatcher.cancel("resize-anchor");
      frameBatcher.cancel("post-resize-settle");
    };
  });

  function maybeArmPrefetchWindow(mid: number, url: string, ratio: number) {
    if (ratio < 0.45 || !url || loadingInitial || closingReader) return;
    const key = `${mid}|${normUrl(url)}`;
    if (key === lastWindowKey) return;
    lastWindowKey = key;
    void api.updateReaderPrefetchWindow(mid, url).catch(() => {});
  }

  function hasActiveExtractionForManga(mid: number): boolean {
    for (const job of Object.values(extractionJobsStore.jobs)) {
      if (
        job.mangaId === mid &&
        (job.state === "queued" || job.state === "running" || job.state === "paused")
      ) {
        return true;
      }
    }
    return false;
  }

  async function prefetchNextChapter(targetNextUrl: string, cacheOnlyOnly = false) {
    if (!targetNextUrl || loadingInitial || appendingNext || closingReader) return;
    const normNext = normUrl(targetNextUrl);
    if (
      strip.some((c) => normUrl(c.url) === normNext) ||
      prefetched.has(normNext) ||
      prefetchingUrls.has(normNext)
    ) {
      return;
    }
    const now = Date.now();
    if (!cacheOnlyOnly) {
      const failUntil = prefetchFailedUntil.get(normNext) ?? 0;
      if (now < failUntil) return;
      const cooldownUntil = appendRetryCooldownUntil.get(normNext) ?? 0;
      if (now < cooldownUntil) return;
    }
    const seq = loadGeneration;
    prefetchingUrls.add(normNext);
    try {
      let chap: ChapterView | null = null;
      try {
        chap = await api.getOfflineChapter(mangaId, targetNextUrl, true);
      } catch {
        if (cacheOnlyOnly || seq !== loadGeneration || closingReader || appendingNext) {
          return;
        }
        if (hasActiveExtractionForManga(mangaId)) {
          prefetchFailedUntil.set(normNext, Date.now() + 3000);
          return;
        }
        chap = await api.getOfflineChapter(mangaId, targetNextUrl, false);
      }
      if (seq !== loadGeneration || closingReader || !chap) return;
      if (!strip.some((c) => normUrl(c.url) === normUrl(chap.url))) {
        prefetched.set(normNext, chap);
        prefetchFailedUntil.delete(normNext);
      }
    } catch {
      if (seq === loadGeneration) {
        prefetchFailedUntil.set(normNext, Date.now() + 8000);
      }
    } finally {
      prefetchingUrls.delete(normNext);
    }
  }

  $effect(() => {
    const jobs = extractionJobsStore.jobs;
    const mid = mangaId;
    const nextUrl = lastChapter?.next ?? null;
    const ready = !loadingInitial && !closingReader && readerSettings.autoNextChapter;
    if (!ready || !nextUrl) return;
    const hasReadyJob = Object.values(jobs).some(
      (j) => j.mangaId === mid && j.state === "ready"
    );
    if (!hasReadyJob) return;
    untrack(() => {
      void prefetchNextChapter(nextUrl, true);
    });
  });

  function clearAiRamAdvisoryTimer() {
    if (aiRamAdvisoryTimer !== null) {
      window.clearTimeout(aiRamAdvisoryTimer);
      aiRamAdvisoryTimer = null;
    }
    aiRamScheduledTargetUrl = null;
  }

  function showAiRamAdvisoryNow(targetUrl: string, mode: "append" | "jump") {
    clearAiRamAdvisoryTimer();
    if (aiRamAdvisory) return;
    quickSettingsOpen = false;
    chapterJumpOpen = false;
    readerMenuOpen = false;
    translatePopoverOpen = false;
    aiRamAdvisory = { targetUrl, mode };
  }

  function maybePromptAiRamExit(targetUrl: string, mode: "append" | "jump"): boolean {
    const currentUrl = activeChapter?.url ?? activeUrl;
    if (
      !shouldPromptAiRamExit({
        aiEnabled: aiTranslateStore.enabled,
        currentChapterUrl: currentUrl,
        targetChapterUrl: targetUrl,
        dismissedTargetUrls: aiRamPromptDismissedUrls,
      })
    ) {
      return false;
    }
    if (aiRamAdvisory) return true;
    if (mode === "append") {
      const normTarget = normUrl(targetUrl);
      if (aiRamScheduledTargetUrl !== normTarget) {
        clearAiRamAdvisoryTimer();
        aiRamScheduledTargetUrl = normTarget;
        aiRamAdvisoryTimer = window.setTimeout(() => {
          aiRamAdvisoryTimer = null;
          aiRamScheduledTargetUrl = null;
          if (closingReader || !aiTranslateStore.enabled) return;
          const liveCur = activeChapter?.url ?? activeUrl;
          if (
            shouldPromptAiRamExit({
              aiEnabled: aiTranslateStore.enabled,
              currentChapterUrl: liveCur,
              targetChapterUrl: targetUrl,
              dismissedTargetUrls: aiRamPromptDismissedUrls,
            })
          ) {
            showAiRamAdvisoryNow(targetUrl, "append");
          }
        }, AI_RAM_ADVISORY_DELAY_MS);
      }
      return true;
    }
    showAiRamAdvisoryNow(targetUrl, mode);
    return true;
  }

  function dismissAiRamAdvisoryAndStay() {
    clearAiRamAdvisoryTimer();
    const cur = aiRamAdvisory;
    aiRamAdvisory = null;
    if (cur && cur.mode === "append") {
      aiRamPromptDismissedUrls.add(normUrl(cur.targetUrl));
    }
  }

  function declineAiRamAdvisoryAndContinue() {
    clearAiRamAdvisoryTimer();
    const cur = aiRamAdvisory;
    aiRamAdvisory = null;
    if (!cur) return;
    aiRamPromptDismissedUrls.add(normUrl(cur.targetUrl));
    if (cur.mode === "append") {
      void appendNextChapter(true);
    } else {
      jumpToChapterDirect(cur.targetUrl);
    }
  }

  function acceptAiRamAdvisoryAndExit() {
    clearAiRamAdvisoryTimer();
    aiRamAdvisory = null;
    void exitReader();
  }

  async function appendNextChapter(explicitRetry = false) {
    const tail = lastChapter;
    if (!tail?.next || appendingNext || loadingInitial) return;
    const normNext = normUrl(tail.next);
    if (strip.some((c) => normUrl(c.url) === normNext)) return;
    if (!explicitRetry && maybePromptAiRamExit(tail.next, "append")) return;
    const cooldownUntil = appendRetryCooldownUntil.get(normNext) ?? 0;
    if (!explicitRetry && Date.now() < cooldownUntil) return;

    const seq = loadGeneration;
    const appendReqId = nextChapterRequestId();
    const targetNextUrl = tail.next;
    appendingNext = true;
    appendFailedError = null;
    preparingNextChapterUrl = targetNextUrl;
    offerNextChapterWebView = false;
    if (preparingNextTimer !== null) {
      window.clearTimeout(preparingNextTimer);
      preparingNextTimer = null;
    }
    if (!offeredWebViewUrls.has(normNext)) {
      preparingNextTimer = window.setTimeout(() => {
        preparingNextTimer = null;
        if (appendingNext && preparingNextChapterUrl === targetNextUrl) {
          offeredWebViewUrls.add(normNext);
          offerNextChapterWebView = true;
        }
      }, 12000);
    }
    try {
      const nextChap =
        prefetched.get(normNext) ??
        (await api.getOfflineChapter(mangaId, tail.next, false, appendReqId));
      if (seq !== loadGeneration) return;
      prefetched.delete(normNext);
      appendRetryCooldownUntil.delete(normNext);
      appendFailedError = null;
      fetchFailureStore.clearChallengeAttempt(targetNextUrl);

      if (strip.some((c) => normUrl(c.url) === normUrl(nextChap.url))) {
        return;
      }

      const anchorScrollTop = scrollEl ? scrollEl.scrollTop : 0;
      const shouldTrimOldest =
        strip.length >= 4 && normUrl(strip[0].url) !== normUrl(activeUrl);

      let removedHeight = 0;
      if (shouldTrimOldest && scrollEl) {
        const firstSection = scrollEl.querySelector<HTMLElement>("[data-chapter-url]");
        if (firstSection) {
          removedHeight = firstSection.getBoundingClientRect().height;
        }
      }

      const removedChapUrl = shouldTrimOldest ? strip[0]?.url : null;
      strip = shouldTrimOldest ? [...strip.slice(1), nextChap] : [...strip, nextChap];
      appendingNext = false;
      if (removedChapUrl) {
        purgeFinishedChapterCache(removedChapUrl);
      }

      await tick();
      if (seq === loadGeneration && scrollEl) {
        const targetTop = shouldTrimOldest
          ? Math.max(0, Math.round(anchorScrollTop - removedHeight))
          : anchorScrollTop;
        scrollEl.scrollTop = targetTop;
        lastScrollOffset = targetTop;
        if (appendAdjustRaf !== null) {
          window.cancelAnimationFrame(appendAdjustRaf);
        }
        appendAdjustRaf = window.requestAnimationFrame(() => {
          appendAdjustRaf = null;
          if (seq === loadGeneration && scrollEl && Math.abs(scrollEl.scrollTop - targetTop) > 120) {
            scrollEl.scrollTop = targetTop;
            lastScrollOffset = targetTop;
          }
          scheduleFocusUpdate();
        });
      }
    } catch (err) {
      if (seq !== loadGeneration || isChapterCancellation(err)) return;
      appendRetryCooldownUntil.set(normNext, Date.now() + APPEND_RETRY_COOLDOWN_MS);
      const formatted = formatAppError(err, settingsStore.value.language);
      appendFailedError = formatted.title;
      const handled = fetchFailureStore.handleFetchError(
        err,
        targetNextUrl,
        () => {
          appendRetryCooldownUntil.delete(normNext);
          void appendNextChapter(true);
        },
        { mangaId, explicitRetry }
      );
      if (!handled) {
        toasts.push(formatted.title, "error");
      }
    } finally {
      if (preparingNextTimer !== null) {
        window.clearTimeout(preparingNextTimer);
        preparingNextTimer = null;
      }
      if (seq === loadGeneration) {
        appendingNext = false;
        preparingNextChapterUrl = null;
        offerNextChapterWebView = false;
      }
    }
  }

  function jumpToChapter(url: string) {
    if (!url) return;
    if (maybePromptAiRamExit(url, "jump")) return;
    jumpToChapterDirect(url);
  }

  function jumpToChapterDirect(url: string) {
    if (!url) return;
    prefetchingUrls.clear();
    prefetchFailedUntil.clear();
    if (activeChapter && normUrl(activeChapter.url) !== normUrl(url)) {
      purgeFinishedChapterCache(activeChapter.url);
    }
    void flushPendingProgress();
    resetZoom();
    quickSettingsOpen = false;
    chapterJumpOpen = false;
    toolbarVisible = true;
    scrollToStartOfContainer();

    const sameRouteProp = url === chapterUrl && initialScrollRatio === 0 && initialPageIndex === 0;
    router.goReader(mangaId, url, 0, 0, true);
    if (sameRouteProp) {
      void loadInitial(url, 0, 0);
    }
  }

  function measureZoomTargetBox(_target: EventTarget | null): {
    rect: RectBox;
    originLeft: number;
    originTop: number;
  } {
    if (!scrollEl) {
      return {
        rect: { left: 0, top: 0, width: window.innerWidth, height: window.innerHeight },
        originLeft: 0,
        originTop: 0,
      };
    }
    const vpRect = scrollEl.getBoundingClientRect();
    if (verticalContentEl) {
      const originLeft = verticalContentEl.offsetLeft;
      const contentWidth = verticalContentEl.offsetWidth || vpRect.width;
      return {
        rect: {
          left: 0,
          top: 0,
          width: contentWidth,
          height: vpRect.height,
        },
        originLeft,
        originTop: 0,
      };
    }
    return {
      rect: { left: 0, top: 0, width: vpRect.width, height: vpRect.height },
      originLeft: 0,
      originTop: 0,
    };
  }

  function findVerticalPageAtPoint(
    clientY: number,
    target: EventTarget | null
  ): { key: string; idx: number } | null {
    if (target instanceof HTMLElement) {
      const direct = target.closest<HTMLElement>("[data-page-key]");
      if (direct?.dataset.pageKey) {
        return {
          key: direct.dataset.pageKey,
          idx: Number(direct.dataset.pageIdx) || 0,
        };
      }
    }
    if (!scrollEl) return null;
    const pages = Array.from(scrollEl.querySelectorAll<HTMLElement>("[data-page-key]"));
    let best: HTMLElement | null = null;
    let bestDist = Number.POSITIVE_INFINITY;
    for (const el of pages) {
      const r = el.getBoundingClientRect();
      if (clientY >= r.top && clientY <= r.bottom && el.dataset.pageKey) {
        return { key: el.dataset.pageKey, idx: Number(el.dataset.pageIdx) || 0 };
      }
      const dist = Math.abs(r.top + r.height / 2 - clientY);
      if (dist < bestDist) {
        bestDist = dist;
        best = el;
      }
    }
    if (best?.dataset.pageKey) {
      return { key: best.dataset.pageKey, idx: Number(best.dataset.pageIdx) || 0 };
    }
    return null;
  }

  function cancelLongPress() {
    if (longPressTimer !== null) {
      window.clearTimeout(longPressTimer);
      longPressTimer = null;
    }
    longPressPointerId = null;
  }

  function findImageTargetAtPoint(
    clientX: number,
    clientY: number,
    rawTarget: EventTarget | null
  ): { token: string; pageIndex: number; chapterUrl: string } | null {
    const extractFromEl = (
      el: HTMLElement
    ): { token: string; pageIndex: number; chapterUrl: string } | null => {
      const token = el.dataset.pageToken;
      if (!token) return null;
      const pageIndex = Number(el.dataset.pageIdx) || 0;
      const chapEl = el.closest<HTMLElement>("[data-chapter-url]");
      const chapUrl = chapEl?.dataset.chapterUrl ?? activeChapter?.url ?? chapterUrl;
      return { token, pageIndex, chapterUrl: chapUrl };
    };

    if (rawTarget instanceof HTMLElement) {
      const direct = rawTarget.closest<HTMLElement>("[data-page-token]");
      if (direct) {
        const extracted = extractFromEl(direct);
        if (extracted) return extracted;
      }
    }

    if (!scrollEl) return null;
    const candidates = Array.from(scrollEl.querySelectorAll<HTMLElement>("[data-page-token]"));
    for (const el of candidates) {
      const img = el.querySelector<HTMLImageElement>("img");
      const box = (img && img.offsetWidth > 0 ? img : el).getBoundingClientRect();
      if (
        box.width > 12 &&
        box.height > 12 &&
        clientX >= box.left - 8 &&
        clientX <= box.right + 8 &&
        clientY >= box.top - 8 &&
        clientY <= box.bottom + 8
      ) {
        const extracted = extractFromEl(el);
        if (extracted) return extracted;
      }
    }

    return null;
  }

  function handleViewportContextMenu(e: MouseEvent) {
    if (loadingInitial || errorState || lockedChapterInfo) return;
    if (e.target instanceof HTMLElement && e.target.closest("button, a, select, input")) {
      return;
    }
    e.preventDefault();
  }

  async function handleDownloadImageAction() {
    if (!imageMenuTarget || imageActionBusy) return;
    const target = imageMenuTarget;
    imageActionBusy = "download";
    try {
      const res = await api.downloadReaderImage(
        target.token,
        manga?.title ?? null,
        target.pageIndex
      );
      imageMenuTarget = null;
      toasts.push(t.readerImgSavedToast(res.savedPath), "success", 3200);
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error", 3600);
    } finally {
      imageActionBusy = null;
    }
  }

  async function handleSetCoverAction() {
    if (!imageMenuTarget || imageActionBusy) return;
    const target = imageMenuTarget;
    imageActionBusy = "cover";
    try {
      const res = await api.setMangaCoverFromPage(mangaId, target.token);
      if (manga) {
        manga = { ...manga, coverToken: res.coverToken };
      }
      libraryCache.updateMangaCover(mangaId, res.coverToken);
      coverCache.invalidate(mangaId);
      libraryCache.invalidate();
      imageMenuTarget = null;
      toasts.push(t.readerImgCoverUpdatedToast, "success", 2600);
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error", 3600);
    } finally {
      imageActionBusy = null;
    }
  }

  function beginPinchZoom(
    source: "touch" | "pointer",
    x1: number,
    y1: number,
    x2: number,
    y2: number,
    target: EventTarget | null
  ) {
    if (!scrollEl) return;
    cancelAllSmoothMotion();
    commitPendingVerticalZoom();
    cancelLongPress();
    if (singleTapTimer !== null) {
      window.clearTimeout(singleTapTimer);
      singleTapTimer = null;
    }
    zoomPanning = false;

    pinchSource = source;
    zoomPinching = true;
    didPanDrag = true;
    suppressNextClickUntil = Date.now() + 360;

    const vpRect = scrollEl.getBoundingClientRect();
    const midX = (x1 + x2) / 2 - vpRect.left;
    const midY = (y1 + y2) / 2 - vpRect.top;

    const box = measureZoomTargetBox(target);
    zoomContentRect = box.rect;
    zoomOriginLeft = box.originLeft;
    zoomOriginTop = box.originTop;

    pinchStartDist = Math.max(8, Math.hypot(x2 - x1, y2 - y1));
    pinchStartScale = Math.max(1, zoomScale);
    pinchStartTx = zoomTx;
    pinchStartTy = 0;
    pinchAnchorContentX = (midX - zoomOriginLeft - pinchStartTx) / pinchStartScale;
    pinchAnchorDocY = (scrollEl.scrollTop + midY) / pinchStartScale;
    pinchBaseDocHeight = readVerticalBaseDocHeight(scrollEl.scrollHeight);
  }

  function updatePinchZoom(x1: number, y1: number, x2: number, y2: number) {
    if (!scrollEl || !zoomPinching) return;
    const dist = Math.max(8, Math.hypot(x2 - x1, y2 - y1));
    const ratio = dist / Math.max(8, pinchStartDist);
    const nextScale = Math.max(1, Math.min(ZOOM_MAX_SCALE, pinchStartScale * ratio));

    const vpRect = scrollEl.getBoundingClientRect();
    const curMidX = (x1 + x2) / 2 - vpRect.left;
    const curMidY = (y1 + y2) / 2 - vpRect.top;
    const rect = zoomContentRect ?? {
      left: 0,
      top: 0,
      width: vpRect.width,
      height: vpRect.height,
    };

    const nextExtraBottom =
      nextScale > 1.005 ? Math.max(0, Math.round(pinchBaseDocHeight * (nextScale - 1))) : 0;
    const rawTx = curMidX - zoomOriginLeft - pinchAnchorContentX * nextScale;
    const clamped =
      nextScale <= 1.005
        ? { tx: 0, ty: 0 }
        : clampZoomPan(
            rawTx,
            0,
            nextScale,
            vpRect.width,
            vpRect.height,
            rect,
            zoomOriginLeft,
            zoomOriginTop
          );
    const desiredScrollTop = Math.max(0, Math.round(pinchAnchorDocY * nextScale - curMidY));

    flushSync(() => {
      verticalZoomExtraBottomPx = nextExtraBottom;
      zoomScale = nextScale;
      zoomTx = clamped.tx;
      zoomTy = 0;
    });
    const maxTop = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
    const clampedTop = Math.max(0, Math.min(maxTop, desiredScrollTop));
    scrollEl.scrollTop = clampedTop;
    lastScrollOffset = clampedTop;
  }

  function endPinchZoom(
    remainingFinger: { x: number; y: number } | null,
    remainingPointerId: number | null = null
  ) {
    if (!zoomPinching) return;
    zoomPinching = false;
    pinchSource = "none";
    suppressNextClickUntil = Date.now() + 280;
    didPanDrag = false;

    if (zoomScale < ZOOM_RESET_THRESHOLD) {
      resetZoom(remainingFinger?.y);
      return;
    }

    if (remainingFinger && scrollEl) {
      panStartX = remainingFinger.x;
      panStartY = remainingFinger.y;
      panOriginTx = zoomTx;
      panOriginTy = zoomTy;
      panOriginScrollTop = scrollEl.scrollTop;
      if (remainingPointerId !== null) {
        activePointerId = remainingPointerId;
      }
      if (zoomScale > 1.01) {
        zoomPanning = true;
      }
    }
    updateFocusNow();
  }

  function handlePointerDown(e: PointerEvent) {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    if (e.target instanceof HTMLElement && e.target.closest("button, a, select, input")) {
      return;
    }
    if (lockedChapterInfo) {
      return;
    }

    cancelVerticalSmoothScroll();

    if (resizeAnchorActive) {
      finalizeResizeAnchorSession(false);
    }

    if (pendingVerticalZoomCommit) {
      commitPendingVerticalZoom();
    }

    activeViewportPointers.add(e.pointerId);
    pinchPointers.set(e.pointerId, { x: e.clientX, y: e.clientY });

    if (activeViewportPointers.size >= 2 || pinchPointers.size >= 2) {
      cancelLongPress();
      if (pinchSource !== "touch" && pinchPointers.size >= 2) {
        const pts = Array.from(pinchPointers.values());
        beginPinchZoom("pointer", pts[0].x, pts[0].y, pts[1].x, pts[1].y, e.target);
      }
      return;
    }

    if (
      e.pointerType !== "mouse" &&
      !loadingInitial &&
      !errorState &&
      !lockedChapterInfo &&
      !quickSettingsOpen &&
      !chapterJumpOpen &&
      imageMenuTarget === null
    ) {
      const hit = findImageTargetAtPoint(e.clientX, e.clientY, e.target);
      if (hit) {
        cancelLongPress();
        longPressPointerId = e.pointerId;
        longPressStartX = e.clientX;
        longPressStartY = e.clientY;
        longPressTimer = window.setTimeout(() => {
          longPressTimer = null;
          longPressPointerId = null;
          if (activeViewportPointers.size !== 1 || didPanDrag || zoomPinching) {
            return;
          }
          if (singleTapTimer !== null) {
            window.clearTimeout(singleTapTimer);
            singleTapTimer = null;
          }
          suppressNextClickUntil = Date.now() + 650;
          imageMenuTarget = {
            ...hit,
            clientX: longPressStartX,
            clientY: longPressStartY,
            isContextMenu: false,
          };
          if (typeof navigator !== "undefined" && typeof navigator.vibrate === "function") {
            navigator.vibrate(16);
          }
        }, 450);
      }
    }

    pointerDownX = e.clientX;
    pointerDownY = e.clientY;
    didPanDrag = false;
    activePointerId = e.pointerId;

    if (zoomScale > 1.01) {
      zoomPanning = true;
      panStartX = e.clientX;
      panStartY = e.clientY;
      panOriginTx = zoomTx;
      panOriginTy = zoomTy;
      panOriginScrollTop = scrollEl?.scrollTop ?? 0;
      if (scrollEl) {
        try {
          scrollEl.setPointerCapture(e.pointerId);
        } catch {
        }
      }
    }
  }

  function handlePointerMove(e: PointerEvent) {
    if (longPressTimer !== null) {
      if (
        activeViewportPointers.size >= 2 ||
        zoomPinching ||
        (longPressPointerId === e.pointerId &&
          Math.hypot(e.clientX - longPressStartX, e.clientY - longPressStartY) > 8)
      ) {
        cancelLongPress();
      }
    }

    if (pinchPointers.has(e.pointerId)) {
      pinchPointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pinchSource === "pointer" && pinchPointers.size >= 2) {
        const pts = Array.from(pinchPointers.values());
        updatePinchZoom(pts[0].x, pts[0].y, pts[1].x, pts[1].y);
        return;
      }
    }
    if (zoomPinching) return;

    if (!zoomPanning || activePointerId !== e.pointerId || !scrollEl || zoomScale <= 1.01) return;
    const dx = e.clientX - panStartX;
    const dy = e.clientY - panStartY;
    if (Math.hypot(dx, dy) > 6) {
      didPanDrag = true;
    }
    const vpRect = scrollEl.getBoundingClientRect();
    const rect = zoomContentRect ?? {
      left: 0,
      top: 0,
      width: vpRect.width,
      height: vpRect.height,
    };
    const clamped = clampZoomPan(
      panOriginTx + dx,
      0,
      zoomScale,
      vpRect.width,
      vpRect.height,
      rect,
      zoomOriginLeft,
      zoomOriginTop
    );
    zoomTx = clamped.tx;
    const maxTop = Math.max(0, scrollEl.scrollHeight - scrollEl.clientHeight);
    const nextTop = Math.max(0, Math.min(maxTop, Math.round(panOriginScrollTop - dy)));
    scrollEl.scrollTop = nextTop;
    lastScrollOffset = nextTop;
  }

  function handlePointerUp(e: PointerEvent) {
    activeViewportPointers.delete(e.pointerId);
    pinchPointers.delete(e.pointerId);
    if (longPressPointerId === e.pointerId || activeViewportPointers.size === 0) {
      cancelLongPress();
    }
    if (pinchSource === "pointer" && pinchPointers.size < 2) {
      const remainingEntry = Array.from(pinchPointers.entries())[0] ?? null;
      endPinchZoom(remainingEntry ? remainingEntry[1] : null, remainingEntry ? remainingEntry[0] : null);
    }
    if (activePointerId !== e.pointerId) return;

    if (zoomPanning) {
      zoomPanning = false;
      if (scrollEl) {
        try {
          scrollEl.releasePointerCapture(e.pointerId);
        } catch {
        }
      }
    }

    activePointerId = null;
  }

  function executeSingleTap(_clientX: number, _clientY: number) {
    toolbarVisible = !toolbarVisible;
    downwardScrollAccum = 0;
    if (!toolbarVisible) {
      readerMenuOpen = false;
    }
  }

  function executeDoubleTap(clientX: number, clientY: number, target: EventTarget | null) {
    const action = behavior.doubleTapAction;
    if (action === "disabled") return;
    if (action === "toggle_toolbar") {
      toolbarVisible = !toolbarVisible;
      downwardScrollAccum = 0;
      if (!toolbarVisible) {
        readerMenuOpen = false;
      }
      return;
    }
    if (action === "next_page") {
      if (scrollEl) {
        const mult = computeVerticalSpeedMultiplier(behavior.navigationSpeed);
        animateVerticalScrollBy(Math.round(scrollEl.clientHeight * 0.78 * mult));
      }
      return;
    }

    if (zoomScale > 1.01) {
      resetZoom(clientY);
      return;
    }
    if (!scrollEl || lockedChapterInfo) return;

    const vpRect = scrollEl.getBoundingClientRect();
    const pointerX = clientX - vpRect.left;
    const pointerY = clientY - vpRect.top;
    const box = measureZoomTargetBox(target);
    zoomContentRect = box.rect;
    zoomOriginLeft = box.originLeft;
    zoomOriginTop = box.originTop;

    const next = computeFocusedZoom(
      pointerX,
      pointerY,
      { scale: 1, tx: 0, ty: 0 },
      ZOOM_TARGET_SCALE,
      vpRect.width,
      vpRect.height,
      box.rect,
      box.originLeft,
      box.originTop
    );

    if (zoomFocusSettleTimer !== null) {
      window.clearTimeout(zoomFocusSettleTimer);
      zoomFocusSettleTimer = null;
    }

    commitPendingVerticalZoom();
    const tappedPage = findVerticalPageAtPoint(clientY, target);
    if (tappedPage) {
      focusedPageIdx =
        totalPages > 0
          ? Math.max(0, Math.min(totalPages - 1, tappedPage.idx))
          : Math.max(0, tappedPage.idx);
    }

    const docYBefore = scrollEl.scrollTop + pointerY;
    const baseHeight = readVerticalBaseDocHeight(scrollEl.scrollHeight);
    const desiredScrollTop = Math.max(
      0,
      Math.round(docYBefore * next.scale - vpRect.height * 0.5)
    );
    animateVerticalZoomTo(next.scale, next.tx, desiredScrollTop, baseHeight);
  }

  function handleViewportClick(e: MouseEvent) {
    if (Date.now() < suppressNextClickUntil) {
      return;
    }
    if (didPanDrag) {
      didPanDrag = false;
      return;
    }
    if (imageMenuTarget !== null) {
      if (!imageActionBusy) imageMenuTarget = null;
      return;
    }
    if (quickSettingsOpen) {
      quickSettingsOpen = false;
      openQuickCat = null;
      return;
    }
    if (chapterJumpOpen) {
      chapterJumpOpen = false;
      return;
    }
    if (translatePopoverOpen) {
      translatePopoverOpen = false;
      return;
    }
    if (e.target instanceof HTMLElement && e.target.closest("button, a, select, input")) {
      return;
    }
    if (lockedChapterInfo) {
      return;
    }
    if (Math.hypot(e.clientX - pointerDownX, e.clientY - pointerDownY) > 14) {
      return;
    }

    const tapX = e.clientX;
    const tapY = e.clientY;

    const runSingleTap = () => {
      executeSingleTap(tapX, tapY);
    };

    const now = Date.now();
    const doubleTapEnabled = behavior.doubleTapAction !== "disabled";
    const isDoubleTap =
      doubleTapEnabled &&
      now - lastTapAt <= 260 &&
      Math.hypot(tapX - lastTapX, tapY - lastTapY) <= 48;

    if (isDoubleTap) {
      lastTapAt = 0;
      if (singleTapTimer !== null) {
        window.clearTimeout(singleTapTimer);
        singleTapTimer = null;
      }
      executeDoubleTap(tapX, tapY, e.target);
      return;
    }

    lastTapAt = now;
    lastTapX = tapX;
    lastTapY = tapY;
    if (!doubleTapEnabled) {
      runSingleTap();
    } else {
      if (singleTapTimer !== null) {
        window.clearTimeout(singleTapTimer);
      }
      singleTapTimer = window.setTimeout(() => {
        singleTapTimer = null;
        runSingleTap();
      }, 220);
    }
  }

  function handleManualVerify(targetUrl?: string) {
    const target = targetUrl || errorState?.blockedUrl || chapterUrl;
    if (!target || verifyingBlocked) return;
    fetchFailureStore.openChallengeForUrl(
      target,
      () => {
        void loadInitial(chapterUrl, initialScrollRatio, initialPageIndex, 0, true);
      },
      mangaId
    );
  }

  async function handleOpenExternalUrl(targetUrl?: string) {
    const target = targetUrl || errorState?.externalUrl || chapterUrl;
    if (!target) return;
    try {
      await api.openExternalUrl(target);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
    }
  }

  async function handleReadInWebView(targetUrl?: string) {
    const target = targetUrl || webViewTargetUrl;
    if (!target || !/^https?:\/\//i.test(target)) return;
    readerMenuOpen = false;
    translatePopoverOpen = false;
    loadGeneration += 1;
    chapterLoadController?.abort();
    chapterLoadController = null;
    inFlightPrimaryChapterKey = null;
    void api.cancelMangaDownload(mangaId).catch(() => {});
    for (const job of Object.values(extractionJobsStore.jobs)) {
      if (
        job.mangaId === mangaId &&
        (job.state === "queued" || job.state === "running" || job.state === "paused")
      ) {
        void api.cancelChapterExtraction(job.jobId).catch(() => {});
      }
    }
    void api.setReaderForegroundState(false).catch(() => {});
    try {
      await fetchFailureStore.openWebViewReaderNow(target, {
        mangaId,
        onTryNormalMode: () => {
          if (errorState || loadingInitial) {
            handleReloadChapter();
          }
        },
      });
    } finally {
      if (!closingReader) {
        void api.setReaderForegroundState(true).catch(() => {});
      }
    }
  }

  function handleWheel(e: WheelEvent) {
    if (!scrollEl || e.ctrlKey) return;
    if (resizeAnchorActive) {
      finalizeResizeAnchorSession(false);
    }

    const norm = normalizeWheelDelta({
      deltaX: e.deltaX,
      deltaY: e.deltaY,
      deltaMode: e.deltaMode,
      viewportWidth: scrollEl.clientWidth || window.innerWidth,
      viewportHeight: scrollEl.clientHeight || window.innerHeight,
    });

    if (Math.abs(norm.dy) < 0.5) return;
    e.preventDefault();
    const mult = computeVerticalSpeedMultiplier(behavior.navigationSpeed);
    const deltaPx = norm.isTrackpad
      ? norm.dy * (0.75 + 0.25 * mult)
      : norm.dy * mult;
    animateVerticalScrollBy(deltaPx, {
      isTrackpad: norm.isTrackpad,
      maxLeadPx: Math.max(scrollEl.clientHeight * 1.4, 900),
    });
  }

  interface VerticalScrollReadSnapshot {
    top: number;
    clientHeight: number;
    scrollHeight: number;
    sections: { url: string; offsetTop: number; offsetHeight: number }[];
    focusSnap: VerticalFocusReadSnapshot | null;
  }

  function readVerticalScrollFrame(): VerticalScrollReadSnapshot | null {
    if (!scrollEl || strip.length === 0 || loadingInitial || resizeAnchorActive) {
      return null;
    }
    const top = scrollEl.scrollTop;
    const clientHeight = scrollEl.clientHeight;
    const scrollHeight = scrollEl.scrollHeight;
    const sectionEls = scrollEl.querySelectorAll<HTMLElement>("[data-chapter-url]");
    const sections: { url: string; offsetTop: number; offsetHeight: number }[] = [];
    for (const sec of sectionEls) {
      sections.push({
        url: sec.dataset.chapterUrl ?? activeUrl,
        offsetTop: sec.offsetTop,
        offsetHeight: sec.offsetHeight,
      });
    }
    const focusSnap =
      Date.now() >= zoomTransitionLockUntil
        ? readVerticalFocusSnapshot(scrollEl, scrollEl.getBoundingClientRect(), top, sectionEls)
        : null;
    return { top, clientHeight, scrollHeight, sections, focusSnap };
  }

  function applyVerticalScrollFrame(snap: VerticalScrollReadSnapshot | null) {
    if (!snap || strip.length === 0 || loadingInitial || resizeAnchorActive) return;

    const suppressHide =
      scrubbing ||
      Date.now() < suppressAutoHideUntil ||
      edgeEngine.isProgrammaticScroll() ||
      edgeGestureEngine.isProgrammaticScroll();
    const { top, clientHeight, scrollHeight, sections, focusSnap } = snap;
    const delta = top - lastScrollOffset;
    showScrollTopBtn = top > 320;

    if (!restoredInitialScroll && restoreTimer !== null && Math.abs(delta) > 15) {
      isUserScrollingBeforeRestore = true;
      window.clearTimeout(restoreTimer);
      restoreTimer = null;
      restoredInitialScroll = true;
    }

    if (delta > 0 && !suppressHide) {
      downwardScrollAccum += delta;
    } else if (delta < 0) {
      downwardScrollAccum = 0;
    }

    if (!suppressHide && toolbarVisible && downwardScrollAccum >= 24 && top > 16) {
      toolbarVisible = false;
      readerMenuOpen = false;
      quickSettingsOpen = false;
      openQuickCat = null;
      chapterJumpOpen = false;
      downwardScrollAccum = 0;
    }
    lastScrollOffset = top;

    const scaleFactor = zoomScale > 1.01 ? zoomScale : 1;
    const unscaledTop = top / scaleFactor;
    const unscaledVpH = clientHeight / scaleFactor;
    const viewportMid = unscaledTop + unscaledVpH * 0.35;

    let currentSection: { url: string; offsetTop: number; offsetHeight: number } | null = null;
    for (const sec of sections) {
      const secBottom = sec.offsetTop + sec.offsetHeight;
      if (viewportMid >= sec.offsetTop && viewportMid <= secBottom) {
        currentSection = sec;
        break;
      }
    }
    if (!currentSection && sections.length > 0) {
      currentSection =
        viewportMid < sections[0].offsetTop ? sections[0] : sections[sections.length - 1];
    }

    let resolvedActiveUrl = activeUrl;
    let resolvedChap: ChapterView | undefined;
    let resolvedChapIdx = -1;
    let resolvedChapLocked = false;
    let chapterChanged = false;

    if (currentSection && restoredInitialScroll) {
      resolvedChapIdx = strip.findIndex((c) => normUrl(c.url) === normUrl(currentSection.url));
      resolvedChap = resolvedChapIdx >= 0 ? strip[resolvedChapIdx] : undefined;
      if (resolvedChap) {
        resolvedChapLocked = isChapterAccessLocked(resolvedChap);
        chapterChanged = normUrl(activeUrl) !== normUrl(resolvedChap.url);
        resolvedActiveUrl = resolvedChap.url;
        activeUrl = resolvedChap.url;
      }
    }

    if (focusSnap) {
      applyVerticalFocusSnapshot(focusSnap, resolvedActiveUrl);
    }

    let currentRatio = 0;
    if (currentSection && restoredInitialScroll && resolvedChap) {
      if (chapterChanged) {
        if (behavior.autoMarkReadOnOpen && !resolvedChapLocked) {
          markChapterReadLocalAndRemote(resolvedChap.url);
        }
        for (let i = 0; i <= resolvedChapIdx - 2; i += 1) {
          const oldChap = strip[i];
          if (oldChap) purgeFinishedChapterCache(oldChap.url);
        }
      }
      if (!resolvedChapLocked) {
        const secHeight = Math.max(1, currentSection.offsetHeight - unscaledVpH);
        const ratio = Math.min(1, Math.max(0, (unscaledTop - currentSection.offsetTop) / secHeight));
        currentRatio = ratio;

        scheduleSaveProgress(resolvedChap.url, resolvedChap.name, ratio, focusedPageIdx);

        if (ratio >= 0.85) {
          markChapterReadLocalAndRemote(resolvedChap.url);
        }
      }
    }

    if (!restoredInitialScroll || appendingNext) return;
    const remaining = scrollHeight - (top + clientHeight);
    if (aiRamAdvisoryTimer !== null && remaining > 2200) {
      clearAiRamAdvisoryTimer();
    }
    const tail = lastChapter;
    if (tail?.next && !isChapterAccessLocked(tail) && readerSettings.autoNextChapter) {
      const prefetchThresholdPx = Math.max(2800, clientHeight * 3);
      if (remaining < 1400) {
        void appendNextChapter();
      } else if (remaining < prefetchThresholdPx || currentRatio >= 0.55) {
        void prefetchNextChapter(tail.next);
      }
    }
  }

  function scheduleScrollFrame() {
    frameBatcher.cancel("focus");
    frameBatcher.schedule("scroll-frame", readVerticalScrollFrame, applyVerticalScrollFrame);
  }

  function handleScroll() {
    cancelLongPress();
    if (!scrollEl || strip.length === 0 || loadingInitial) return;
    if (resizeAnchorActive) return;
    if (verticalScroller.isActive()) {
      verticalScroller.notifyExternalScroll(scrollEl.scrollTop);
    }
    scheduleScrollFrame();
  }

  function scheduleSaveProgress(url: string, name: string, ratio: number, pageIndex: number) {
    pendingProgress = { mangaId, url, name, ratio, pageIndex };
    maybeArmPrefetchWindow(mangaId, url, ratio);
    const norm = normUrl(url);
    const now = Date.now();
    if (norm !== lastNotifEmitUrl || now - lastNotifEmitAt >= 1500) {
      emitReadingNotification(!closingReader, false, ratio, pageIndex);
    }
    if (ratio >= 0.95 && !reportedFinishedChapterUrls.has(norm)) {
      reportedFinishedChapterUrls.add(norm);
      void api.reportReaderScrollRatio(mangaId, url, ratio).catch(() => {});
    }
    if (saveTimer !== null) {
      window.clearTimeout(saveTimer);
    }
    saveTimer = window.setTimeout(() => {
      void flushPendingProgress();
    }, 900);
  }

  async function toggleBookmark() {
    if (!manga) return;
    try {
      const next = await api.toggleBookmark(manga.id);
      manga = { ...manga, bookmarked: next };
      toasts.push(next ? t.toastBookmarkAdded : t.toastBookmarkRemoved, "success", 1800);
    } catch {
    }
  }

  function toggleQuickSettings() {
    if (!popoverGuard.canAct()) return;
    popoverGuard.lock();
    const opening = !quickSettingsOpen;
    quickSettingsOpen = opening;
    openQuickCat = null;
    if (opening) {
      chapterJumpOpen = false;
    }
  }

  function toggleChapterJump() {
    if (!popoverGuard.canAct()) return;
    popoverGuard.lock();
    chapterJumpOpen = !chapterJumpOpen;
    quickSettingsOpen = false;
    openQuickCat = null;
  }

  function openFullSettings(section: SettingsSection) {
    quickSettingsOpen = false;
    openQuickCat = null;
    chapterJumpOpen = false;
    if (activeChapter && !loadingInitial) {
      let ratio = 0;
      if (scrollEl) {
        const maxScroll = Math.max(1, scrollEl.scrollHeight - scrollEl.clientHeight);
        ratio = Math.min(1, Math.max(0, scrollEl.scrollTop / maxScroll));
      }
      router.updateCurrentReaderPosition(activeChapter.url, ratio, focusedPageIdx);
    }
    captureCurrentProgressNow(false);
    router.goSettings(section);
  }

  async function exitReader() {
    if (closingReader) return;
    closingReader = true;
    clearAiRamAdvisoryTimer();
    aiRamAdvisory = null;
    loadGeneration += 1;
    inFlightPrimaryChapterKey = null;
    chapterLoadController?.abort();
    chapterLoadController = null;
    void api.cancelMangaDownload(mangaId).catch(() => {});
    aiTranslateStore.resetForReaderExit();
    flushPendingMangaSettings();
    captureCurrentProgressNow(false);
    await flushPendingProgress(false);
    await api.clearReaderSession().catch(() => {});
    await api.purgeMangaPageCache(mangaId).catch(() => {});
    applyKeepScreenOn(false);
    const prev = router.peekBack();
    if (prev && prev.name === "manga" && prev.id === mangaId) {
      router.goBack();
      return;
    }
    if (errorState || !prev) {
      router.goManga(mangaId, true);
      return;
    }
    if (!router.goBack()) {
      router.goManga(mangaId, true);
    }
  }

  function resetToAutoMode() {
    void resetMangaReaderSettingsToGlobal();
  }

  function setNavigationSpeed(speed: number) {
    const clamped = Math.max(1, Math.min(10, Math.round(speed)));
    updateMangaReaderSettings((r) => {
      r.behavior.navigationSpeed = clamped;
    }, 120);
  }

  function toggleDim() {
    updateMangaReaderSettings((r) => {
      r.vertical.dimUnfocused = !r.vertical.dimUnfocused;
    });
  }

  function setDimLevel(val: number) {
    updateMangaReaderSettings((r) => {
      r.vertical.dimLevel = val;
    }, 120);
  }

  function toggleAutoNext() {
    updateMangaReaderSettings((r) => {
      r.autoNextChapter = !r.autoNextChapter;
    });
  }

  function toggleNoGap() {
    const turningOff = effectiveNoGap;
    if (turningOff) {
      updateMangaReaderSettings((r) => {
        r.vertical.noGapMode = false;
        if (isAutoWebtoonActive) {
          r.autoWebtoonDetect = false;
        }
        if (r.vertical.pageGapPx === 0) {
          r.vertical.pageGapPx = 12;
          r.gapPx = 12;
        }
      });
    } else {
      updateMangaReaderSettings((r) => {
        r.vertical.noGapMode = true;
      });
    }
  }

  function setVerticalGapPx(val: number) {
    const clamped = Math.max(0, Math.min(48, Math.round(val)));
    updateMangaReaderSettings((r) => {
      r.vertical.noGapMode = false;
      r.vertical.pageGapPx = clamped;
      r.gapPx = clamped;
      if (isAutoWebtoonActive && clamped > 0) {
        r.autoWebtoonDetect = false;
      }
    }, 120);
  }

  function setReaderBg(bg: ReaderBg) {
    updateMangaReaderSettings((r) => {
      r.readerBg = bg;
    });
  }

  function handleReloadChapter() {
    readerMenuOpen = false;
    void loadInitial(activeUrl || chapterUrl, initialScrollRatio, initialPageIndex, 0, true);
  }

  function handleReportIssue() {
    readerMenuOpen = false;
    const err = errorState;
    const codeLabel = err ? (err.reasonCode ?? err.code ?? t.errGenericTitle) : "READER";
    const idLine = err?.reportId ? `\nReport ID: ${err.reportId}` : "";
    const detailText = err
      ? `${t.errTechCode}: ${codeLabel}${idLine}\n${t.feedbackDescLabel}: ${err.detail}`
      : `Chapter: ${activeChapter?.name ?? activeChapterRef?.name ?? ""}\nURL: ${activeUrl || chapterUrl}`;
    feedbackDraft.setPrefill({
      kind: "bug",
      title: err
        ? `[${t.diagSourceReportPrefix}] ${codeLabel}: ${err.title}`
        : `[${t.diagSourceReportPrefix}] ${manga?.title ?? t.readingFallback}`,
      description: detailText,
      attachLogs: false,
    });
    router.goSettings("sources", "feedback");
  }

  async function copyDiagnosticReport() {
    readerMenuOpen = false;
    const err = errorState;
    const payload = [
      `title=${manga?.title ?? ""}`,
      `chapter=${activeChapter?.name ?? activeChapterRef?.name ?? ""}`,
      `url=${activeUrl || chapterUrl}`,
      err ? `code=${err.reasonCode ?? err.code ?? ""}` : "",
      err?.reportId ? `report_id=${err.reportId}` : "",
      err?.detail ? `detail=${err.detail}` : "",
    ]
      .filter(Boolean)
      .join("\n");
    try {
      await navigator.clipboard.writeText(payload);
      toasts.push(t.copiedToast, "info", 1800);
    } catch {
    }
  }

  const aiCfg = $derived(settingsStore.value.aiTranslation);
  const currentActiveChapterUrl = $derived(activeChapter?.url ?? activeUrl ?? chapterUrl);
  const currentFocusedToken = $derived(activeChapter?.images?.[focusedPageIdx] ?? null);
  const currentFocusedPageKey = $derived(`${currentActiveChapterUrl}:${focusedPageIdx}`);
  const currentFocusedRender = $derived(aiTranslateStore.getEntry(currentFocusedPageKey)?.render ?? null);

  $effect(() => {
    if (
      aiCfg.triggerMode === "auto_chapter" &&
      activeChapter &&
      !loadingInitial &&
      !aiTranslateStore.enabled &&
      !aiTranslateStore.getReadinessIssue()
    ) {
      aiTranslateStore.setEnabled(true, activeChapter.url);
    }
  });

  $effect(() => {
    if (!aiTranslateStore.enabled || !activeChapter || loadingInitial) {
      lastAiTranslatePrefetchChapter = "";
      clearAiRamAdvisoryTimer();
      return;
    }
    if (aiTranslateStore.getReadinessIssue()) return;
    const chUrl = activeChapter.url;
    const immediate = lastAiTranslatePrefetchChapter !== chUrl;
    lastAiTranslatePrefetchChapter = chUrl;
    aiTranslateStore.prefetchWindow(
      mangaId,
      chUrl,
      activeChapter.images,
      focusedPageIdx,
      immediate
    );
  });

  function retranslateCurrentPage(forceRefresh: boolean) {
    if (!activeChapter) return;
    if (aiTranslateStore.getReadinessIssue()) return;
    aiTranslateStore.requestTranslateNow(
      mangaId,
      activeChapter.url,
      activeChapter.images,
      focusedPageIdx,
      forceRefresh
    );
  }

  async function handleBakeTranslatedImageAction() {
    const target = imageMenuTarget;
    if (!target || imageActionBusy !== null) return;
    const entry = aiTranslateStore.getEntry(`${target.chapterUrl}:${target.pageIndex}`);
    if (!entry?.render) return;
    imageActionBusy = "bake";
    try {
      await api.bakeTranslatedPageImage(
        target.token,
        entry.render,
        manga?.title ?? null,
        target.pageIndex
      );
      toasts.push(t.aiSavedTranslatedToast, "success", 2200);
      imageMenuTarget = null;
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3200);
    } finally {
      imageActionBusy = null;
    }
  }

  const showChrome = $derived(
    toolbarVisible || loadingInitial || Boolean(errorState) || Boolean(lockedChapterInfo)
  );
  const readerSubtitle = $derived(activeChapter?.name ?? activeChapterRef?.name ?? "");
  const externalTargetUrl = $derived(
    errorState?.externalUrl || errorState?.blockedUrl || activeUrl || chapterUrl
  );
  const webViewTargetUrl = $derived(
    /^https?:\/\//i.test(externalTargetUrl)
      ? externalTargetUrl
      : manga?.url && /^https?:\/\//i.test(manga.url)
        ? manga.url
        : ""
  );
  const tuneStrings = $derived(getEngineTuneStrings(settingsStore.value.language));
  const readerTuneUrl = $derived(webViewTargetUrl);
  const readerIsCanvasChapter = $derived(
    readerTuneUrl ? engineTuneStore.isChapterCanvasMode(readerTuneUrl) : false
  );
  const readerTuneState = $derived(
    readerTuneUrl ? engineTuneStore.getCachedState(readerTuneUrl, "manga", mangaId) : null
  );

  function buildReaderTuneContext() {
    return {
      url: readerTuneUrl,
      kind: "manga" as const,
      isCanvas: readerIsCanvasChapter,
      mangaId,
      chapterUrl: activeUrl || chapterUrl,
      crossCheckUrl: activeChapter?.next || activeChapter?.prev || null,
      onReloadApplied: () => handleReloadChapter(),
    };
  }
</script><div
  class="relative flex h-full w-full flex-col overflow-hidden"
  style="background-color: {readerBackdrop()};"
>
  <div
    class="reader-chrome-spring fixed top-0 right-0 left-0 z-30"
    data-chrome-hidden={!showChrome ? "true" : undefined}
    style="opacity: {showChrome ? 1 : 0}; visibility: {showChrome
      ? 'visible'
      : 'hidden'}; pointer-events: {showChrome
      ? 'auto'
      : 'none'}; transform: translate3d(0, {showChrome ? '0px' : '-16px'}, 0);"
  >
    <GlassTopBar
      title={manga?.title ?? t.readingFallback}
      subtitle={readerSubtitle}
      onBack={exitReader}
      backLabel={t.back}
    >
      {#snippet actions()}
        <button
          type="button"
          use:pressable
          onclick={() => {
            readerMenuOpen = false;
            translatePopoverOpen = !translatePopoverOpen;
          }}
          aria-label={t.aiTranslateBtn}
          aria-pressed={aiTranslateStore.enabled}
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style={aiTranslateStore.enabled
            ? "background-color: var(--primary-fill); color: var(--primary-fg);"
            : "color: var(--text);"}
        >
          <Languages size={16} strokeWidth={2.1} />
        </button>

        <button
          type="button"
          use:pressable
          onclick={handleReloadChapter}
          aria-label={t.retry}
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style={errorState
            ? "background-color: var(--primary-fill); color: var(--primary-fg);"
            : "color: var(--text);"}
        >
          <RotateCw size={16} strokeWidth={2.1} class={loadingInitial ? "animate-spin" : ""} />
        </button>

        <div class="relative">
          <button
            type="button"
            use:pressable
            onclick={() => {
              readerMenuOpen = !readerMenuOpen;
              if (readerMenuOpen && readerTuneUrl) {
                void engineTuneStore.refreshState(
                  readerTuneUrl,
                  "manga",
                  readerIsCanvasChapter,
                  mangaId
                );
              }
            }}
            aria-label="Menu"
            aria-expanded={readerMenuOpen}
            class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
            style="color: var(--text);"
          >
            <MoreHorizontal size={17} strokeWidth={2.1} />
          </button>

          {#if readerMenuOpen}
            <button
              type="button"
              aria-label={t.cancel}
              onclick={() => {
                readerMenuOpen = false;
              }}
              class="fixed inset-0 z-30 bg-transparent"
            ></button>

            <div
              transition:glassMenu|local={{ origin: "top right", duration: 190 }}
              role="menu"
              class="glass-menu absolute top-full right-0 z-40 mt-2 min-w-[276px] overflow-hidden rounded-[20px] py-1.5"
            >
              {#if readerTuneUrl}
                <EngineLevelRoller
                  label={tuneStrings.tuneEngineLabel}
                  undoLabel={tuneStrings.undoLabel}
                  saveLabel={tuneStrings.saveLabel}
                  savedLabel={tuneStrings.savedLabel}
                  confirmLevelAria={tuneStrings.confirmLevelAria}
                  level={readerTuneState?.activeLevel ?? 0}
                  canUndo={readerTuneState?.canUndo ?? false}
                  isPinned={Boolean(readerTuneState?.pinnedEngine)}
                  onProposeLevel={(nextLevel) => {
                    readerMenuOpen = false;
                    engineTuneStore.requestLevelConfirm(
                      buildReaderTuneContext(),
                      readerTuneState?.activeLevel ?? 0,
                      nextLevel
                    );
                  }}
                  onUndo={() => {
                    readerMenuOpen = false;
                    void engineTuneStore.undoLevel(buildReaderTuneContext());
                  }}
                  onSave={mangaId > 0
                    ? () => {
                        void engineTuneStore.savePinnedEngine(buildReaderTuneContext());
                      }
                    : undefined}
                />
                <button
                  type="button"
                  role="menuitem"
                  onclick={() => {
                    readerMenuOpen = false;
                    engineTuneStore.openReportWrong(buildReaderTuneContext());
                  }}
                  class="flex w-full items-center gap-2.5 px-4 py-2.5 text-left text-[13.5px] font-medium"
                  style="color: var(--text);"
                >
                  <AlertTriangle size={15} strokeWidth={1.9} />
                  <span>{tuneStrings.reportWrongLabel}</span>
                </button>
                <div class="mx-3 my-1 h-px" style="background-color: var(--divider);"></div>
              {/if}

              <button
                type="button"
                role="menuitem"
                onclick={handleReloadChapter}
                class="flex w-full items-center gap-2.5 px-4 py-2.5 text-left text-[13.5px] font-medium"
                style="color: var(--text);"
              >
                <RotateCw size={15} strokeWidth={1.9} />
                <span>{t.retry}</span>
              </button>

              {#if webViewTargetUrl}
                <button
                  type="button"
                  role="menuitem"
                  onclick={() => {
                    readerMenuOpen = false;
                    void handleReadInWebView(webViewTargetUrl);
                  }}
                  class="flex w-full items-center gap-2.5 px-4 py-2.5 text-left text-[13.5px] font-medium"
                  style="color: var(--text);"
                >
                  <Globe size={15} strokeWidth={1.9} />
                  <span>{t.readInWebViewBtn}</span>
                </button>
              {/if}

              {#if externalTargetUrl}
                <button
                  type="button"
                  role="menuitem"
                  onclick={() => {
                    readerMenuOpen = false;
                    void handleOpenExternalUrl(externalTargetUrl);
                  }}
                  class="flex w-full items-center gap-2.5 px-4 py-2.5 text-left text-[13.5px] font-medium"
                  style="color: var(--text);"
                >
                  <ExternalLink size={15} strokeWidth={1.9} />
                  <span>{t.openInBrowserBtn}</span>
                </button>
              {/if}

              {#if errorState?.blockedUrl || errorState?.code === "VERIFICATION_REQUIRED"}
                <button
                  type="button"
                  role="menuitem"
                  disabled={verifyingBlocked}
                  onclick={() => {
                    readerMenuOpen = false;
                    void handleManualVerify(errorState?.blockedUrl || externalTargetUrl);
                  }}
                  class="flex w-full items-center gap-2.5 px-4 py-2.5 text-left text-[13.5px] font-medium disabled:opacity-45"
                  style="color: var(--text);"
                >
                  <ShieldCheck size={15} strokeWidth={1.9} />
                  <span>{verifyingBlocked ? t.waitingVerification : t.openVerification}</span>
                </button>
              {/if}

              <div class="mx-3 my-1 h-px" style="background-color: var(--divider);"></div>

              <button
                type="button"
                role="menuitem"
                onclick={handleReportIssue}
                class="flex w-full items-center gap-2.5 px-4 py-2.5 text-left text-[13.5px] font-medium"
                style="color: var(--text);"
              >
                <Bug size={15} strokeWidth={1.9} />
                <span>{t.feedbackReportSourceShortcut}</span>
              </button>

              <button
                type="button"
                role="menuitem"
                onclick={() => void copyDiagnosticReport()}
                class="flex w-full items-center gap-2.5 px-4 py-2.5 text-left text-[13.5px] font-medium"
                style="color: var(--text);"
              >
                <Copy size={15} strokeWidth={1.9} />
                <span>Copy diagnostic report</span>
              </button>
            </div>
          {/if}
        </div>
      {/snippet}
    </GlassTopBar>
  </div>

  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={scrollEl}
    onscroll={handleScroll}
    onwheel={handleWheel}
    onpointerdown={handlePointerDown}
    onpointermove={handlePointerMove}
    onpointerup={handlePointerUp}
    onpointercancel={handlePointerUp}
    oncontextmenu={handleViewportContextMenu}
    onclick={handleViewportClick}
    use:pauseOnUserInput={edgeEngine}
    use:stopOnUserInput={edgeGestureEngine}
    class="reader-no-scrollbar relative h-full w-full select-none overflow-y-auto overscroll-none"
    style="{zoomPinching
      ? 'touch-action: none;'
      : zoomScale > 1.01
        ? zoomPanning
          ? 'touch-action: none; cursor: grabbing;'
          : 'touch-action: none; cursor: grab;'
        : 'touch-action: pan-y;'} overflow-anchor: {resizeAnchorActive ? 'none' : 'auto'};"
  >
    {#if loadingInitial}
      <div class="flex h-full w-full flex-col items-center justify-center gap-5 px-6">
        <LatticeLoader size="lg" label={t.loadingPages} showTimer />
        <button
          type="button"
          use:pressable
          onclick={() => void exitReader()}
          class="btn-secondary press-spring h-10 rounded-full px-5 text-[13px]"
        >
          <X size={14} strokeWidth={2.1} />
          <span>{t.cancel}</span>
        </button>
      </div>
    {:else if lockedChapterInfo}
      <div
        in:backdropFade|local={{ duration: 150 }}
        class="flex h-full w-full items-center justify-center overflow-y-auto px-4"
        style="padding-top: calc(76px + var(--safe-top)); padding-bottom: calc(80px + var(--safe-bottom));"
      >
        <div class="p-4"></div>
      </div>
    {:else if errorState}
      <div
        in:backdropFade|local={{ duration: 150 }}
        class="flex h-full w-full items-center justify-center overflow-y-auto px-5"
        style="padding-top: calc(76px + var(--safe-top)); padding-bottom: calc(84px + var(--safe-bottom));"
      >
        <ReaderErrorCard
          error={errorState}
          fallbackUrl={activeUrl || chapterUrl}
          onReload={handleReloadChapter}
          onOpenExternal={(url) => void handleOpenExternalUrl(url)}
          onVerify={(url) => void handleManualVerify(url)}
          verifying={verifyingBlocked}
        />
      </div>
    {:else}
      {#key verticalChapterTransitionKey}
        <div
          bind:this={verticalContentEl}
          in:backdropFade|local={{ duration: 170 }}
          class="mx-auto flex w-full max-w-[900px] flex-col items-center pt-16"
          style="padding-left: max({effectiveVerticalMarginPx}px, var(--safe-left)); padding-right: max({effectiveVerticalMarginPx}px, var(--safe-right)); padding-bottom: calc(7.5rem + {verticalZoomExtraBottomPx}px); {verticalZoomStyle}"
        >
          {#each strip as chap, chapIdx (chap.url)}
            {@const isActiveChap = normUrl(chap.url) === normUrl(activeUrl)}
            <section data-chapter-url={chap.url} class="flex w-full flex-col">
              {#if chapIdx > 0}
                <div class="card-surface my-7 flex flex-col items-center gap-1.5 px-4 py-3 text-center">
                  <div class="text-[11px]" style="color: var(--text-muted);">
                    {t.chapterDividerFinished(strip[chapIdx - 1]?.name ?? "")}
                  </div>
                  <div class="flex w-full items-center gap-3 text-[12px] font-bold">
                    <div class="h-px flex-1" style="background-color: var(--divider);"></div>
                    <span style="color: var(--text);">{chap.name}</span>
                    <div class="h-px flex-1" style="background-color: var(--divider);"></div>
                  </div>
                </div>
              {/if}

              {#if isChapterAccessLocked(chap)}
                <div class="my-4 w-full"></div>
              {:else}
                <div data-chapter-pages class="flex w-full flex-col" style="gap: {effectiveVerticalGapPx}px;">
                  {#each chap.images as token, imgIdx (`${chap.url}:${imgIdx}`)}
                    {@const pKey = `${chap.url}:${imgIdx}`}
                    {@const aiEntry = aiTranslateStore.enabled ? aiTranslateStore.getEntry(pKey) : undefined}
                    <div class="reader-page-contain w-full">
                      <PageImage
                        {token}
                        index={imgIdx}
                        pageKey={pKey}
                        loadMode={computePageLoadMode(
                          imgIdx,
                          focusedPageIdx,
                          readerSettings.preloadImages,
                          isActiveChap
                        )}
                        dimEnabled={vCfg.dimUnfocused && vCfg.dimLevel > 0}
                        skipBroken={behavior.skipBrokenImages}
                        renderOverlay={aiEntry?.render ?? null}
                        translating={aiEntry?.status === "loading"}
                        overlayMode={aiCfg.overlayMode}
                        maskOpacityPercent={aiCfg.maskOpacityPercent}
                        peekAllOriginal={aiTranslateStore.peekOriginal}
                        onImageLoaded={(info) => handlePageImageLoaded(chap.url, info)}
                      />
                    </div>
                  {/each}
                </div>
              {/if}
            </section>
          {/each}

          <div
            class="mt-10 flex min-h-14 w-full flex-col items-center justify-center gap-3 px-4"
            style="overflow-anchor: none;"
          >
            {#if appendingNext}
              <div in:viewReveal|local={{ duration: 150, y: 4 }}>
                <LatticeLoader size="sm" label={t.loadingNextChapter} inline />
              </div>
            {:else if appendFailedError && lastChapter?.next}
              <div class="card-surface flex flex-col items-center gap-2.5 px-5 py-3.5 text-center">
                <span class="text-[12.5px] font-medium" style="color: var(--text-muted);">
                  {appendFailedError}
                </span>
                <div class="flex items-center gap-2">
                  <button
                    type="button"
                    use:pressable
                    onclick={() => {
                      if (lastChapter?.next) {
                        appendRetryCooldownUntil.delete(normUrl(lastChapter.next));
                        void appendNextChapter(true);
                      }
                    }}
                    class="btn-primary press-spring relative z-[25] h-10 rounded-[12px] px-5 text-[13px]"
                  >
                    <RotateCw size={14} />
                    <span>{t.retry}</span>
                  </button>
                  <button
                    type="button"
                    use:pressable
                    onclick={() => {
                      if (lastChapter?.next) jumpToChapter(lastChapter.next);
                    }}
                    class="btn-secondary press-spring relative z-[25] h-10 rounded-[12px] px-4 text-[13px]"
                  >
                    <span>{t.nextChapter}</span>
                    <ChevronRight size={15} />
                  </button>
                </div>
              </div>
            {:else if lastChapter?.next}
              <button
                type="button"
                use:pressable
                onclick={() => {
                  if (lastChapter?.next) jumpToChapter(lastChapter.next);
                }}
                class="btn-primary press-spring relative z-[25] h-11 rounded-[14px] px-6 text-[14px]"
              >
                <span>{t.nextChapter}</span>
                <ChevronRight size={16} />
              </button>
            {:else}
              <div
                class="card-surface px-5 py-3 text-[12px] font-medium"
                style="color: var(--text-muted);"
              >
                {t.reachedLatest}
              </div>
            {/if}
          </div>
        </div>
      {/key}
    {/if}
  </div>

  {#if !loadingInitial && !errorState && !lockedChapterInfo && activeChapter && totalPages > 0}
    <div
      class="reader-chrome-spring fixed bottom-0 left-0 z-30"
      data-chrome-hidden={!toolbarVisible ? "true" : undefined}
      style="right: calc(max(16px, var(--safe-right)) + 64px); padding-bottom: calc(26px + var(--safe-bottom)); padding-left: max(12px, var(--safe-left)); opacity: {toolbarVisible
        ? 1
        : 0}; visibility: {toolbarVisible ? 'visible' : 'hidden'}; pointer-events: {toolbarVisible
        ? 'auto'
        : 'none'}; transform: translate3d(0, {toolbarVisible ? '0px' : '16px'}, 0);"
    >
      <div class="glass-strong flex h-[52px] items-center gap-2 rounded-full px-2.5">
        <button
          type="button"
          use:pressable
          disabled={!activeChapter.prev}
          onclick={() => activeChapter?.prev && jumpToChapter(activeChapter.prev)}
          aria-label={t.prevChapterTooltip}
          class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-full disabled:opacity-30"
          style="color: var(--text);"
        >
          <ChevronLeft size={16} />
        </button>

        <span
          class="shrink-0 text-[11.5px] font-bold tabular-nums"
          style="color: var(--text);"
        >
          {focusedPageIdx + 1}/{totalPages}
        </span>

        <RangeSlider
          min={1}
          max={Math.max(1, totalPages)}
          step={1}
          value={Math.min(totalPages, focusedPageIdx + 1)}
          instantTouch={true}
          ariaLabel={t.readerProgressSeek}
          onDragStart={() => {
            scrubbing = true;
          }}
          onDragEnd={() => {
            scrubbing = false;
          }}
          onInput={(val) => {
            seekToPage(Math.round(val) - 1);
          }}
          class="min-w-0 flex-1"
        />

        <button
          type="button"
          use:pressable
          disabled={!activeChapter.next}
          onclick={() => activeChapter?.next && jumpToChapter(activeChapter.next)}
          aria-label={t.nextChapterTooltip}
          class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-full disabled:opacity-30"
          style="color: var(--text);"
        >
          <ChevronRight size={16} />
        </button>
      </div>
    </div>
  {/if}

  {#if $edgeHoldGestureEnabled && !loadingInitial && !errorState && !lockedChapterInfo && zoomScale <= 1.01 && !quickSettingsOpen && !chapterJumpOpen && imageMenuTarget === null}
    <div
      data-no-touch-guard
      class="fixed top-0 bottom-0 left-0 z-20"
      style="width: calc(100% / 3); touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; -webkit-tap-highlight-color: transparent;"
      aria-hidden="true"
      use:edgeGesture={{
        engine: edgeGestureEngine,
        direction: -1,
        speed: $scrollSpeed,
        onHoldChange: (info) => {
          edgeHold = info;
        },
      }}
    ></div>
    <div
      data-no-touch-guard
      class="fixed top-0 right-0 bottom-0 z-20"
      style="width: calc(100% / 3); touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; -webkit-tap-highlight-color: transparent;"
      aria-hidden="true"
      use:edgeGesture={{
        engine: edgeGestureEngine,
        direction: 1,
        speed: $scrollSpeed,
        onHoldChange: (info) => {
          edgeHold = info;
        },
      }}
    ></div>
    {#if edgeHold.holding}
      <div
        class="pointer-events-none fixed left-1/2 z-40 -translate-x-1/2 rounded-full px-3 py-1.5 text-[12px] font-semibold tabular-nums"
        style="top: calc(12px + var(--safe-top)); background: rgb(0 0 0 / 0.72); color: #fff; -webkit-backdrop-filter: blur(10px); backdrop-filter: blur(10px);"
      >
        {Math.round(edgeHold.speed)} px/s
      </div>
    {/if}
  {/if}

  <NavFab
    mode="reader"
    visible={showChrome}
    bookmarked={Boolean(manga?.bookmarked)}
    onChapters={toggleChapterJump}
    onBookmark={() => void toggleBookmark()}
    onReaderSettings={toggleQuickSettings}
    onOpenExternal={() => void handleOpenExternalUrl(externalTargetUrl)}
  />

  <GlassSheet
    open={chapterJumpOpen && Boolean(manga)}
    onClose={closeReaderOverlays}
    maxHeight="80dvh"
    frosted={true}
    openDuration={520}
    closeDuration={360}
    distance={84}
  >
    {#if manga}
      <div
        class="flex items-center justify-between gap-2 border-b px-4 pt-1 pb-3"
        style="border-color: var(--divider);"
      >
        <div class="flex items-center gap-2">
          <h2 class="text-[16px] font-bold" style="color: var(--text);">{t.chaptersHeading}</h2>
          <span class="chip-neutral px-2 py-0.5 tabular-nums">{manga.chapters.length}</span>
        </div>
        <button
          type="button"
          use:pressable
          onclick={closeReaderOverlays}
          aria-label={t.cancel}
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style="background-color: var(--chip-bg); color: var(--text);"
        >
          <X size={16} />
        </button>
      </div>

      <div class="px-4 pt-3 pb-2">
        <div class="inset-field flex h-10 items-center gap-2 px-3">
          <Search size={14} style="color: var(--text-muted);" />
          <input
            type="text"
            bind:value={chapterJumpQuery}
            placeholder={t.filterChapters}
            class="min-w-0 flex-1 bg-transparent text-[13px] outline-none placeholder:text-[var(--text-subtle)]"
            style="color: var(--text);"
          />
        </div>
      </div>

      <div class="min-h-0 flex-1 overflow-y-auto px-4 pb-3">
        <div class="card-surface overflow-hidden">
          {#each filteredJumpChapters() as ch, idx (ch.url)}
            {@const isCurrent = normUrl(ch.url) === normUrl(activeUrl)}
            {#if idx > 0}
              <div class="mx-4 h-px" style="background-color: var(--divider);"></div>
            {/if}
            <button
              type="button"
              use:pressable
              onclick={() => jumpToChapter(ch.url)}
              class="press-spring flex min-h-[48px] w-full items-center justify-between gap-2 px-4 py-2.5 text-left"
              style={isCurrent
                ? "background-color: var(--primary-fill); color: var(--primary-fg);"
                : `color: ${ch.read ? 'var(--text-muted)' : 'var(--text)'};`}
            >
              <span class="min-w-0 truncate text-[13.5px] font-semibold">{ch.name}</span>
              <div class="flex shrink-0 items-center gap-1.5">

                {#if ch.read}
                  <Check size={14} class="shrink-0" />
                {/if}
              </div>
            </button>
          {/each}
        </div>
      </div>
    {/if}
  </GlassSheet>

  <GlassSheet
    open={quickSettingsOpen}
    onClose={closeReaderOverlays}
    maxHeight="84dvh"
    frosted={true}
    openDuration={540}
    closeDuration={380}
    distance={92}
  >
    <div
      class="flex items-center justify-between gap-2 border-b px-4 pt-1 pb-3"
      style="border-color: var(--divider);"
    >
      <h2 class="text-[16px] font-bold" style="color: var(--text);">{t.readerSection}</h2>
      <div class="flex items-center gap-2">
        <button
          type="button"
          use:pressable
          onclick={() => openFullSettings("reader")}
          class="btn-secondary press-spring h-8 rounded-full px-3 text-[12px]"
        >
          <ExternalLink size={12} />
          <span>{t.openFullSettingsBtn}</span>
        </button>
        <button
          type="button"
          use:pressable
          onclick={closeReaderOverlays}
          aria-label={t.cancel}
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style="background-color: var(--chip-bg); color: var(--text);"
        >
          <X size={16} />
        </button>
      </div>
    </div>

    <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-4 py-3 text-[13px]">
      {#if hasCustomMangaSettings || effectiveOverride !== null}
        <div class="card-surface flex items-center justify-between gap-2 px-4 py-3">
          <span class="font-semibold" style="color: var(--text);">{t.perMangaSettingsBadge}</span>
          <button
            type="button"
            use:pressable
            onclick={resetToAutoMode}
            class="btn-secondary press-spring h-8 rounded-full px-3 text-[12px]"
          >
            <RotateCcw size={12} />
            <span>{t.resetMangaSettingsBtn}</span>
          </button>
        </div>
      {/if}

      <div class="card-surface flex flex-col gap-3 px-4 py-3.5">
        <div class="flex items-center justify-between gap-2">
          <span class="font-bold" style="color: var(--text);">{t.a11yBatterySaverTitle}</span>
          {#if !isBatterySaverActive(settingsStore.value.accessibility.batterySaver)}
            <SquishSwitch
              size="sm"
              checked={false}
              ariaLabel={t.a11yBatterySaverTitle}
              onchange={(checked) => {
                if (checked) {
                  applyBatterySaverMode(getPreferredBatterySaverFpsMode(), "manual");
                }
              }}
            />
          {:else}
            {@const bsMode = settingsStore.value.accessibility.batterySaver}
            <div
              class="inset-field inline-grid grid-cols-3 rounded-[10px] p-0.5"
              role="radiogroup"
              aria-label={t.a11yBatterySaverTitle}
            >
              {#each [
                { value: "fps60" as const, label: t.a11yBatterySaverFps60 },
                { value: "fps30" as const, label: t.a11yBatterySaverFps30 },
                { value: "off" as const, label: t.a11yBatterySaverOff },
              ] as opt (opt.value)}
                {@const active = bsMode === opt.value}
                <button
                  type="button"
                  role="radio"
                  aria-checked={active}
                  use:pressable
                  onclick={() => applyBatterySaverMode(opt.value, "manual")}
                  class="press-spring min-w-[38px] rounded-[8px] px-2 py-1 text-[11.5px] font-bold"
                  style={active
                    ? "background-color: var(--primary-fill); color: var(--primary-fg);"
                    : "color: var(--text-muted);"}
                >
                  {opt.label}
                </button>
              {/each}
            </div>
          {/if}
        </div>
        <div class="h-px" style="background-color: var(--divider);"></div>
        <div class="flex items-center justify-between gap-2">
          <span class="font-bold" style="color: var(--text);">{t.edgeGestureLabel}</span>
          <SquishSwitch
            size="sm"
            checked={$edgeHoldGestureEnabled}
            ariaLabel={t.edgeGestureLabel}
            onchange={(checked) => edgeHoldGestureEnabled.set(checked)}
          />
        </div>
        <div class="h-px" style="background-color: var(--divider);"></div>
        <div class="flex items-center justify-between gap-2">
          <span class="font-bold" style="color: var(--text);">{t.edgeScrollLabel}</span>
          <SquishSwitch
            size="sm"
            checked={$edgeScrollEnabled}
            ariaLabel={t.edgeScrollLabel}
            onchange={(checked) => edgeScrollEnabled.set(checked)}
          />
        </div>
        <div class="flex flex-col gap-1.5">
          <div class="flex items-center justify-between gap-2">
            <span class="font-medium" style="color: var(--text-muted);">{t.edgeScrollSpeedLabel}</span>
            <span class="text-[12px] font-semibold tabular-nums" style="color: var(--text-muted);">
              {$scrollSpeed} px/s
            </span>
          </div>
          <RangeSlider
            min={20}
            max={600}
            step={10}
            value={$scrollSpeed}
            ariaLabel={t.edgeScrollSpeedLabel}
            onInput={(v) => scrollSpeed.set(v)}
            class="w-full"
          />
        </div>
      </div>

      <div class="card-surface overflow-hidden">
        <button
          type="button"
          use:pressable
          onclick={() => (openQuickCat = openQuickCat === "layout" ? null : "layout")}
          aria-expanded={openQuickCat === "layout"}
          class="press-spring press-row flex min-h-[52px] w-full items-center justify-between gap-2 px-4 py-3 text-left"
        >
          <span class="font-bold" style="color: var(--text);">{t.readerCatLayout}</span>
          <ChevronDown
            size={15}
            class="chevron-rot"
            data-open={openQuickCat === "layout"}
            style="color: var(--text-muted);"
          />
        </button>

        <CollapsiblePanel open={openQuickCat === "layout"}>
          <div
            class="flex flex-col gap-3.5 border-t px-4 py-3.5"
            style="border-color: var(--divider);"
          >
            <div class="flex items-center justify-between gap-2">
              <span class="font-medium" style="color: var(--text);">{t.noGapModeLabel}</span>
              <SquishSwitch
                size="sm"
                checked={effectiveNoGap}
                ariaLabel={t.noGapModeLabel}
                onchange={toggleNoGap}
              />
            </div>

            {#if !effectiveNoGap}
              <div class="flex flex-col gap-1.5">
                <span class="font-medium" style="color: var(--text);">{t.gapLabel(vCfg.pageGapPx)}</span>
                <RangeSlider
                  min={0}
                  max={48}
                  step={2}
                  value={vCfg.pageGapPx}
                  ariaLabel={t.gapLabel(vCfg.pageGapPx)}
                  onInput={(v) => setVerticalGapPx(v)}
                  class="w-full"
                />
              </div>
            {/if}

            <div class="flex items-center justify-between gap-2">
              <span class="font-medium" style="color: var(--text);">{t.autoAppendNext}</span>
              <SquishSwitch
                size="sm"
                checked={readerSettings.autoNextChapter}
                ariaLabel={t.autoAppendNext}
                onchange={toggleAutoNext}
              />
            </div>
          </div>
        </CollapsiblePanel>
      </div>

      <div class="card-surface overflow-hidden">
        <button
          type="button"
          use:pressable
          onclick={() => (openQuickCat = openQuickCat === "display" ? null : "display")}
          aria-expanded={openQuickCat === "display"}
          class="press-spring press-row flex min-h-[52px] w-full items-center justify-between gap-2 px-4 py-3 text-left"
        >
          <span class="font-bold" style="color: var(--text);">{t.readerCatDisplay}</span>
          <ChevronDown
            size={15}
            class="chevron-rot"
            data-open={openQuickCat === "display"}
            style="color: var(--text-muted);"
          />
        </button>

        <CollapsiblePanel open={openQuickCat === "display"}>
          <div
            class="flex flex-col gap-3.5 border-t px-4 py-3.5"
            style="border-color: var(--divider);"
          >
            <div class="flex items-center justify-between gap-3">
              <span class="font-medium" style="color: var(--text);">{t.readerBg}</span>
              <div
                use:springSegmentedPill={readerSettings.readerBg}
                class="inset-field inline-grid grid-cols-3 rounded-[12px] p-1"
                role="radiogroup"
                aria-label={t.readerBg}
              >
                {#each [["dark", t.bgDark], ["light", t.bgLight], ["follow_theme", t.bgAppTheme]] as [val, label] (val)}
                  {@const active = readerSettings.readerBg === val}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={active}
                    aria-label={label}
                    title={label}
                    data-seg-active={active ? "true" : undefined}
                    use:pressable
                    onclick={() => setReaderBg(val as ReaderBg)}
                    class="press-spring flex h-8 w-9 items-center justify-center rounded-[9px]"
                    style="color: {active ? 'var(--primary-fg)' : 'var(--text-muted)'};"
                  >
                    {#if val === "dark"}
                      <Moon size={15} aria-hidden="true" />
                    {:else if val === "light"}
                      <Sun size={15} aria-hidden="true" />
                    {:else}
                      <Monitor size={15} aria-hidden="true" />
                    {/if}
                  </button>
                {/each}
              </div>
            </div>

            <div class="flex flex-col gap-2">
              <div class="flex items-center justify-between">
                <span class="font-medium" style="color: var(--text);">{t.dimUnfocusedLabel}</span>
                <SquishSwitch
                  size="sm"
                  checked={vCfg.dimUnfocused}
                  ariaLabel={t.dimUnfocusedLabel}
                  onchange={toggleDim}
                />
              </div>
              {#if vCfg.dimUnfocused}
                <div class="flex items-center gap-2.5">
                  <RangeSlider
                    min={0}
                    max={100}
                    step={5}
                    value={vCfg.dimLevel}
                    ariaLabel={t.dimLevelLabel(vCfg.dimLevel)}
                    onInput={(v) => setDimLevel(v)}
                    class="min-w-0 flex-1"
                  />
                  <span class="w-9 text-right tabular-nums" style="color: var(--text-muted);">
                    {vCfg.dimLevel}%
                  </span>
                </div>
              {/if}
            </div>
          </div>
        </CollapsiblePanel>
      </div>

      <div class="card-surface overflow-hidden">
        <button
          type="button"
          use:pressable
          onclick={() => (openQuickCat = openQuickCat === "controls" ? null : "controls")}
          aria-expanded={openQuickCat === "controls"}
          class="press-spring press-row flex min-h-[52px] w-full items-center justify-between gap-2 px-4 py-3 text-left"
        >
          <span class="font-bold" style="color: var(--text);">{t.readerCatControls}</span>
          <ChevronDown
            size={15}
            class="chevron-rot"
            data-open={openQuickCat === "controls"}
            style="color: var(--text-muted);"
          />
        </button>

        <CollapsiblePanel open={openQuickCat === "controls"}>
          <div
            class="flex flex-col gap-3.5 border-t px-4 py-3.5"
            style="border-color: var(--divider);"
          >
            {#if deviceEnv.isMobile}
              <div class="flex items-center justify-between gap-3">
                <span class="font-medium" style="color: var(--text);">{t.a11yOneHandedTitle}</span>
                <div
                  use:springSegmentedPill={settingsStore.value.accessibility.oneHandedMode}
                  class="inset-field inline-grid grid-cols-3 rounded-[12px] p-1"
                  role="radiogroup"
                  aria-label={t.a11yOneHandedTitle}
                >
                  {#each [
                    ["left", t.a11yOneHandedLeft],
                    ["right", t.a11yOneHandedRight],
                    ["default", t.a11yOneHandedDefault],
                  ] as [mode, label] (mode)}
                    {@const active = settingsStore.value.accessibility.oneHandedMode === mode}
                    <button
                      type="button"
                      role="radio"
                      aria-checked={active}
                      aria-label={label}
                      title={label}
                      use:pressable
                      onclick={() =>
                        settingsStore.update((d) => {
                          d.accessibility.oneHandedMode = mode as OneHandedMode;
                        })}
                      class="press-spring flex h-8 w-9 items-center justify-center rounded-[9px]"
                      style="color: {active ? 'var(--primary-fg)' : 'var(--text-muted)'};"
                    >
                      {#if mode === "left"}
                        <PanelLeft size={15} aria-hidden="true" />
                      {:else if mode === "right"}
                        <PanelRight size={15} aria-hidden="true" />
                      {:else}
                        <Smartphone size={15} aria-hidden="true" />
                      {/if}
                    </button>
                  {/each}
                </div>
              </div>
            {/if}

            <div class="flex items-center justify-between gap-2">
              <span class="font-medium" style="color: var(--text);">{t.keepScreenOnLabel}</span>
              <SquishSwitch
                size="sm"
                checked={behavior.keepScreenOn}
                ariaLabel={t.keepScreenOnLabel}
                onchange={(checked) => {
                  updateMangaReaderSettings((r) => {
                    r.behavior.keepScreenOn = checked;
                  });
                }}
              />
            </div>

            <div class="flex items-center justify-between gap-2">
              <span class="font-medium" style="color: var(--text);">{t.skipBrokenImagesLabel}</span>
              <SquishSwitch
                size="sm"
                checked={behavior.skipBrokenImages}
                ariaLabel={t.skipBrokenImagesLabel}
                onchange={(checked) => {
                  updateMangaReaderSettings((r) => {
                    r.behavior.skipBrokenImages = checked;
                  });
                }}
              />
            </div>

            <div class="flex flex-col gap-1.5">
              <span class="font-medium" style="color: var(--text);">
                {t.navigationSpeedLabel(behavior.navigationSpeed)}
              </span>
              <RangeSlider
                min={1}
                max={10}
                step={1}
                value={behavior.navigationSpeed}
                ariaLabel={t.navigationSpeedLabel(behavior.navigationSpeed)}
                onInput={(v) => setNavigationSpeed(v)}
                class="w-full"
              />
            </div>
          </div>
        </CollapsiblePanel>
      </div>
    </div>
  </GlassSheet>

  <GlassSheet
    open={Boolean(imageMenuTarget)}
    onClose={() => {
      if (!imageActionBusy) imageMenuTarget = null;
    }}
  >
    {#if imageMenuTarget}
      <div class="flex flex-col gap-2.5 px-4 pt-1 pb-2">
        <div class="flex items-center justify-between gap-2 pb-1">
          <span class="text-[15px] font-bold" style="color: var(--text);">
            {t.readerImgActionTitle(imageMenuTarget.pageIndex + 1)}
          </span>
          <button
            type="button"
            disabled={imageActionBusy !== null}
            onclick={() => {
              imageMenuTarget = null;
            }}
            aria-label={t.cancel}
            class="flex h-9 w-9 items-center justify-center rounded-full"
            style="background-color: var(--chip-bg); color: var(--text);"
          >
            <X size={16} />
          </button>
        </div>

        <div class="card-surface overflow-hidden">
          <button
            type="button"
            disabled={imageActionBusy !== null}
            use:pressable
            onclick={() => void handleDownloadImageAction()}
            class="press-spring flex min-h-[56px] w-full items-center gap-3 px-4 py-3 text-left disabled:opacity-50"
          >
            <span class="icon-tile">
              {#if imageActionBusy === "download"}
                <Loader2 size={16} class="animate-spin" />
              {:else}
                <Download size={16} />
              {/if}
            </span>
            <span class="text-[14px] font-semibold" style="color: var(--text);">
              {t.readerImgDownloadBtn}
            </span>
          </button>

          <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>

          <button
            type="button"
            disabled={imageActionBusy !== null}
            use:pressable
            onclick={() => void handleSetCoverAction()}
            class="press-spring flex min-h-[56px] w-full items-center gap-3 px-4 py-3 text-left disabled:opacity-50"
          >
            <span class="icon-tile">
              {#if imageActionBusy === "cover"}
                <Loader2 size={16} class="animate-spin" />
              {:else}
                <ImageIcon size={16} />
              {/if}
            </span>
            <span class="text-[14px] font-semibold" style="color: var(--text);">
              {t.readerImgSetCoverBtn}
            </span>
          </button>

          {#if aiTranslateStore.getEntry(`${imageMenuTarget.chapterUrl}:${imageMenuTarget.pageIndex}`)?.render}
            <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>

            <button
              type="button"
              disabled={imageActionBusy !== null}
              use:pressable
              onclick={() => void handleBakeTranslatedImageAction()}
              class="press-spring flex min-h-[56px] w-full items-center gap-3 px-4 py-3 text-left disabled:opacity-50"
            >
              <span class="icon-tile">
                {#if imageActionBusy === "bake"}
                  <Loader2 size={16} class="animate-spin" />
                {:else}
                  <Languages size={16} />
                {/if}
              </span>
              <span class="text-[14px] font-semibold" style="color: var(--text);">
                {t.aiSaveTranslatedPageBtn}
              </span>
            </button>
          {/if}
        </div>
      </div>
    {/if}
  </GlassSheet>

  <GlassSheet open={aiRamAdvisory !== null} onClose={dismissAiRamAdvisoryAndStay}>
    {#if aiRamAdvisory}
      <div class="flex flex-col gap-3.5 px-4 pt-1 pb-3">
        <div class="flex items-start justify-between gap-2.5">
          <div class="flex items-center gap-2.5">
            <span
              class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full"
              style="background-color: color-mix(in srgb, var(--accent) 16%, transparent); color: var(--accent);"
            >
              <AlertTriangle size={18} />
            </span>
            <h3 class="text-[15px] font-bold leading-snug" style="color: var(--text);">
              {t.aiRamExitTitle}
            </h3>
          </div>
          <button
            type="button"
            onclick={dismissAiRamAdvisoryAndStay}
            aria-label={t.cancel}
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-full"
            style="background-color: var(--chip-bg); color: var(--text);"
          >
            <X size={15} />
          </button>
        </div>

        <p class="text-[13px] leading-relaxed" style="color: var(--text-muted);">
          {t.aiRamExitBody}
        </p>

        <div class="flex flex-col gap-2 pt-1">
          <button
            type="button"
            use:pressable
            onclick={acceptAiRamAdvisoryAndExit}
            class="btn-primary press-spring flex h-11 w-full items-center justify-center gap-2 rounded-[14px] px-4 text-[13.5px] font-semibold"
          >
            <LogOut size={16} />
            <span>{t.aiRamExitConfirmBtn}</span>
          </button>
          <button
            type="button"
            use:pressable
            onclick={declineAiRamAdvisoryAndContinue}
            class="btn-secondary press-spring flex h-10 w-full items-center justify-center gap-2 rounded-[14px] px-4 text-[13px] font-semibold"
          >
            <span>{t.aiRamExitContinueBtn}</span>
          </button>
        </div>
      </div>
    {/if}
  </GlassSheet>

  <ReaderTranslatePopover
    open={translatePopoverOpen}
    {mangaId}
    chapterUrl={currentActiveChapterUrl}
    currentPageToken={currentFocusedToken}
    currentPageIndex={focusedPageIdx}
    mangaTitle={manga?.title ?? null}
    currentRender={currentFocusedRender}
    onClose={() => {
      translatePopoverOpen = false;
    }}
    onRetranslateCurrent={retranslateCurrentPage}
    onPrefsChanged={(forceOcr = false) => {
      if (aiTranslateStore.enabled) {
        retranslateCurrentPage(forceOcr);
      }
    }}
  />
  {#if preparingNextChapterUrl}
    <div
      class="fixed bottom-6 left-1/2 z-[90] flex -translate-x-1/2 items-center gap-3 rounded-full px-4 py-2.5 shadow-xl"
      style="background-color: var(--surface-elevated); border: 1px solid var(--divider); color: var(--text);"
    >
      <Loader2 size={14} class="animate-spin" />
      <span class="text-[12px] font-semibold">preparing next chapter</span>
      {#if offerNextChapterWebView}
        <button
          type="button"
          use:pressable
          onclick={() => {
            const u = preparingNextChapterUrl;
            preparingNextChapterUrl = null;
            offerNextChapterWebView = false;
            if (u) {
              void handleReadInWebView(u);
            }
          }}
          class="press-spring rounded-full px-2.5 py-1 text-[11px] font-bold"
          style="background-color: var(--primary-fill); color: var(--primary-fg);"
        >
          Open in WebView
        </button>
      {/if}
    </div>
  {/if}
</div>
