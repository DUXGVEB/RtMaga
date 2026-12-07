<script lang="ts">
  import {
    ArrowLeft,
    Bookmark,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Download,
    ExternalLink,
    Hand,
    Image as ImageIcon,
    List,
    Loader2,
    PanelLeft,
    PanelRight,
    RotateCcw,
    Search,
    SlidersHorizontal,
    Smartphone,
    Sparkles,
    X,
    ZoomOut,
  } from "lucide-svelte";
  import { flushSync, tick, untrack } from "svelte";
  import {
    api,
    formatAppError,
    isChapterAccessLocked,
    isPaywallAppError,
  } from "../lib/api";
  import {
    isChapterCancellation,
    isStaleChapterLoad,
    nextChapterRequestId,
    shouldIgnoreChapterLoadFailure,
  } from "../lib/chapterLoadRace";
  import ChapterAccessBadge from "../lib/components/ChapterAccessBadge.svelte";
  import ChapterLockState from "../lib/components/ChapterLockState.svelte";
  import FloatingControls from "../lib/components/FloatingControls.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import PageImage from "../lib/components/PageImage.svelte";
  import SourceDiagnosticCard from "../lib/components/SourceDiagnosticCard.svelte";
  import SquishSwitch from "../lib/components/SquishSwitch.svelte";
  import {
    adaptiveReaderPanel,
    backdropFade,
    badgePop,
    collapseReveal,
    createOverlayGuard,
    drawerSlide,
    popoverPop,
    prefersReducedMotion,
    viewReveal,
  } from "../lib/motion";
  import {
    captureIntraPageFocalRatio,
    clampZoomPan,
    computeAnchoredVerticalScrollTop,
    computeAnchoredZoom,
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
  import { coverCache } from "../lib/stores/coverCache.svelte";
  import { deviceEnv } from "../lib/stores/deviceEnv.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { readingNotificationStore } from "../lib/stores/readingNotification.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { normalizeReaderSettings, settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import type {
    ChapterAccessState,
    ChapterView,
    FloatingEdge,
    FloatingScreenKey,
    FormattedAppError,
    MangaView,
    OneHandedMode,
    OrientationLockMode,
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
  let verifyingBlocked = $state(false);
  let loggingIn = $state(false);
  let errorState = $state<FormattedAppError | null>(null);
  let toolbarVisible = $state(true);
  let quickSettingsOpen = $state(false);
  let openQuickCat = $state<"layout" | "display" | "controls" | null>(null);
  let quickFloatConfig = $state<"scrollToTop" | "orientationLock" | null>(null);
  let chapterJumpOpen = $state(false);
  let chapterJumpQuery = $state("");
  let imageMenuTarget = $state<{
    token: string;
    pageIndex: number;
    chapterUrl: string;
    clientX: number;
    clientY: number;
    isContextMenu: boolean;
  } | null>(null);
  let imageActionBusy = $state<"download" | "cover" | null>(null);
  const popoverGuard = createOverlayGuard(160);
  const isCompactMobile = $derived(deviceEnv.layoutTier === "compact");

  function closeReaderOverlays() {
    if (!popoverGuard.canAct()) return;
    popoverGuard.lock(140);
    chapterJumpOpen = false;
    quickSettingsOpen = false;
    openQuickCat = null;
    quickFloatConfig = null;
    imageMenuTarget = null;
  }
  let showScrollTopBtn = $state(false);
  let controlsDimmed = $state(false);
  let chapterDetectedLayout = $state<"manga" | "webtoon" | null>(null);

  // Double-tap / double-click focused zoom & 2-finger pinch-to-zoom state (`1.0` .. `3.0`).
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
  let pendingVerticalZoomCommit: {
    targetScale: number;
    targetScrollTop: number;
    extraBottomPx: number;
  } | null = null;
  let verticalZoomCommitTimer: number | null = null;

  let verticalChapterTransitionKey = $state(0);
  const pageDimOpacityCache = new WeakMap<HTMLElement, number>();
  const pageDimScrimCache = new WeakMap<HTMLElement, HTMLElement>();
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

  // Viewport focus tracking.
  let focusedKeys = $state<Set<string>>(new Set());
  let focusedPageIdx = $state(0);

  let scrollEl = $state<HTMLDivElement | null>(null);
  let verticalContentEl = $state<HTMLDivElement | null>(null);
  let lastScrollOffset = 0;
  let prefetched = new Map<string, ChapterView>();
  let prefetchingUrls = new Set<string>();
  let chapterLoadController: AbortController | null = null;
  let activeChapterRequestId = 0;
  let inFlightPrimaryChapterKey: string | null = null;
  let purgedChapterUrls = new Set<string>();
  let saveTimer: number | null = null;
  let mangaSettingsSaveTimer: number | null = null;
  let pendingMangaSettings: { id: number; settings: ReaderSettings } | null = null;
  let idleDimTimer: number | null = null;
  let toolbarAutoHideTimer: number | null = null;
  // Rigid resize-session page/scroll position anchor (locks viewed page across live resize).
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
      horizontal: { ...safe.horizontal },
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
      // Ignore error.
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
    const bg: ReaderBg = readerSettings.readerBg;
    if (bg === "dark") return "#0b0b0d";
    if (bg === "light") return "#f7f7f8";
    return "var(--bg)";
  });

  const zoomTransitionCss = $derived(
    zoomPanning || zoomPinching || zoomSuppressTransition
      ? "none"
      : `transform ${ZOOM_ANIM_MS}ms cubic-bezier(0.22, 1, 0.36, 1)`
  );

  const verticalZoomStyle = $derived(
    zoomScale > 1.005 || Math.abs(zoomTx) > 0.5 || Math.abs(zoomTy) > 0.5
      ? `transform: translate3d(${zoomTx}px, ${zoomTy}px, 0) scale(${zoomScale}); backface-visibility: hidden; transform-origin: 0 0; will-change: transform; transition: ${zoomTransitionCss};`
      : `transform: translate3d(0px, 0px, 0px) scale(1); backface-visibility: hidden; transform-origin: 0 0; transition: ${zoomTransitionCss};`
  );

  function clearPendingVerticalZoomCommit() {
    if (verticalZoomCommitTimer !== null) {
      window.clearTimeout(verticalZoomCommitTimer);
      verticalZoomCommitTimer = null;
    }
    pendingVerticalZoomCommit = null;
  }

  /**
   * Synchronously commits a finished (or interrupted) GPU vertical zoom animation into
   * real `scrollTop` + `verticalZoomExtraBottomPx` with `zoomTy = 0` so there is zero jump.
   */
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

  /**
   * Smoothly animates vertical zoom (`1x <-> Nx` or bubble-to-bubble) purely on the GPU via
   * `translate3d(tx, st0 - st1, 0) scale(targetScale)` while keeping `scrollTop` steady during
   * the 230ms transition, then seamlessly commits `scrollTop = st1` with `zoomTy = 0`.
   */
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

    // Visually, shifting by `ty = st0 - st1` while keeping `scrollTop = st0` places every
    // pixel at the exact same viewport coordinate as `scrollTop = st1` with `ty = 0`.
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

  function scheduleToolbarAutoHide() {
    if (toolbarAutoHideTimer !== null) {
      window.clearTimeout(toolbarAutoHideTimer);
      toolbarAutoHideTimer = null;
    }
    const secs = behavior.toolbarAutoHideSecs;
    if (
      !toolbarVisible ||
      secs <= 0 ||
      quickSettingsOpen ||
      quickFloatConfig !== null ||
      chapterJumpOpen ||
      scrubbing
    ) {
      return;
    }
    toolbarAutoHideTimer = window.setTimeout(() => {
      toolbarAutoHideTimer = null;
      if (
        !quickSettingsOpen &&
        quickFloatConfig === null &&
        !chapterJumpOpen &&
        !scrubbing &&
        Date.now() >= suppressAutoHideUntil
      ) {
        toolbarVisible = false;
      }
    }, secs * 1000);
  }

  function wakeFloatingControls() {
    controlsDimmed = false;
    if (idleDimTimer !== null) {
      window.clearTimeout(idleDimTimer);
    }
    if (settingsStore.value.floating.autoDimInReader) {
      idleDimTimer = window.setTimeout(() => {
        idleDimTimer = null;
        if (!quickSettingsOpen && quickFloatConfig === null && !chapterJumpOpen) {
          controlsDimmed = true;
        }
      }, 2400);
    }
  }

  function applyKeepScreenOn(enabled: boolean) {
    void api.setKeepScreenOn(enabled).catch(() => {});
  }

  $effect(() => {
    void applyKeepScreenOn(behavior.keepScreenOn);
  });

  $effect(() => {
    void toolbarVisible;
    void quickSettingsOpen;
    void quickFloatConfig;
    void chapterJumpOpen;
    void behavior.toolbarAutoHideSecs;
    scheduleToolbarAutoHide();
  });

  // Re-evaluate continuous vertical dim scrim opacities immediately when dim settings change.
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

    // Re-evaluate active page index when real page dimensions replace aspect placeholders.
    scheduleFocusUpdate();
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

  // Pure READ phase for vertical focus & smoothstep dim interpolation (zero DOM writes).
  function readVerticalFocusSnapshot(
    el: HTMLElement,
    preReadScrollRect?: DOMRect,
    preReadScrollTop?: number
  ): VerticalFocusReadSnapshot {
    const scrollRect = preReadScrollRect ?? el.getBoundingClientRect();
    const scrollTop = preReadScrollTop ?? el.scrollTop;
    const dimActive = vCfg.dimUnfocused && vCfg.dimLevel > 0;
    const dimLevel = vCfg.dimLevel;
    const pageEls = el.querySelectorAll<HTMLElement>("[data-page-key]");
    const pages: VerticalPageReadEntry[] = [];

    for (const pageEl of pageEls) {
      const r = pageEl.getBoundingClientRect();
      const chapterUrl =
        pageEl.closest<HTMLElement>("[data-chapter-url]")?.dataset.chapterUrl ?? activeUrl;
      pages.push({
        pageKey: pageEl.dataset.pageKey ?? "",
        pageIdx: Number(pageEl.dataset.pageIdx) || 0,
        chapterUrl,
        top: r.top,
        height: r.height,
        bottom: r.bottom,
        scrim: dimActive ? getCachedDimScrim(pageEl) : null,
      });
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

  // Pure WRITE phase for vertical focus & GPU dim scrim opacity (zero DOM reads).
  function applyVerticalFocusSnapshot(snap: VerticalFocusReadSnapshot, targetActiveUrl = activeUrl) {
    const nextFocused = new Set<string>();
    const viewportBottom = snap.viewportTop + snap.viewportHeight;
    const centerY = snap.viewportTop + snap.viewportHeight * 0.45;
    const normActive = normUrl(targetActiveUrl);

    let best: VerticalPageReadEntry | null = null;
    let bestScore = Number.NEGATIVE_INFINITY;
    let bestInActive: VerticalPageReadEntry | null = null;
    let bestInActiveScore = Number.NEGATIVE_INFINITY;

    for (const item of snap.pages) {
      const coversCenter = item.top <= centerY && item.bottom >= centerY;
      if (coversCenter && item.pageKey) {
        nextFocused.add(item.pageKey);
      }
      const visibleOverlap = Math.max(
        0,
        Math.min(item.bottom, viewportBottom) - Math.max(item.top, snap.viewportTop)
      );
      const elCenter = item.top + item.height / 2;
      const dist = Math.abs(elCenter - centerY);
      // Prioritize pages actually covering viewport focal line (fixes tall webtoon midpoint drift),
      // then largest visible overlap, falling back to closest midpoint distance when off-screen.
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

    if (best?.pageKey) {
      nextFocused.add(best.pageKey);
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

    // Batched WRITE: continuous smoothstep dim-mode opacity on GPU scrims only.
    if (snap.dimActive && snap.viewportHeight > 0) {
      for (const item of snap.pages) {
        if (!item.scrim) continue;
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
      }
    }

    if (
      nextFocused.size !== focusedKeys.size ||
      Array.from(nextFocused).some((k) => !focusedKeys.has(k))
    ) {
      focusedKeys = nextFocused;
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

  // Strict READ phase for locked resize anchor restoration (zero DOM or reactive writes).
  function readLockedResizeSnapshot(): LockedResizeReadSnapshot | null {
    if (!scrollEl || !lockedResizeAnchor || loadingInitial || strip.length === 0) return null;
    const anchor = lockedResizeAnchor;

    // Vertical READ phase: measure viewport, optional zoomed container, and anchored page together.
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

  // Strict WRITE phase for locked resize anchor restoration (zero DOM reads).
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
      // Frame 1: apply final locked anchor via strict Read->Write.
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
          // Frame 2: settle focus/dim & progress after browser commits final layout (zero Read-after-Write).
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

    // Coalesce multiple window.resize + ResizeObserver events into at most ONE Read->Write rAF pass.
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
    const matchedIdx = chapters.findIndex((c) => normUrl(c.url) === normUrl(activeChapter.url));
    const ratio = overrideRatio ?? computeCurrentChapterRatio();
    const pageIdx = overridePageIndex ?? focusedPageIdx;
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
      idleDimTimer,
      toolbarAutoHideTimer,
      singleTapTimer,
      resizeSettleTimer,
      zoomFocusSettleTimer,
      longPressTimer,
    ]) {
      if (timer !== null) window.clearTimeout(timer);
    }
    restoreTimer = null;
    idleDimTimer = null;
    toolbarAutoHideTimer = null;
    singleTapTimer = null;
    resizeSettleTimer = null;
    zoomFocusSettleTimer = null;
    longPressTimer = null;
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
    errorState = null;
    strip = [];
    focusedKeys = new Set();
    focusedPageIdx = Math.max(0, pageIndex);
    prefetchingUrls.clear();
    prefetched.clear();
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
      const cachedManga = libraryCache.getMangaDetail(mangaId);
      let mangaData: MangaView | null = cachedManga;
      let chapterData: ChapterView;
      const streamedSlots: Array<string | undefined> = [];
      let hadStreamedPages = false;
      const handleChapterStream = (ev: import("../lib/types").ChapterLoadEvent) => {
        if (signal.aborted || seq !== loadGeneration || ev.event !== "pageReady") return;
        streamedSlots[ev.pageIndex] = ev.imageToken;
        // Emit only the contiguous ready prefix 0..k so out-of-order arrivals never shift page indices.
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
        chapterData = await api.getChapterStream(
          targetUrl,
          mangaId,
          handleChapterStream,
          "primary",
          reqId
        );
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
          api.getChapterStream(targetUrl, mangaId, handleChapterStream, "primary", reqId),
        ]);
        if (signal.aborted || seq !== loadGeneration) return;
        if (mangaData) {
          libraryCache.setMangaDetail(mangaData);
        }
        manga = mangaData;
      }

      strip = [chapterData];
      activeUrl = chapterData.url;
      loadingInitial = false;
      if (inFlightPrimaryChapterKey === primaryKey) {
        inFlightPrimaryChapterKey = null;
      }

      void deviceEnv.setOrientationLock(readerSettings.orientationLock);

      if (isChapterAccessLocked(chapterData)) {
        toolbarVisible = true;
        restoredInitialScroll = true;
        wakeFloatingControls();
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

      // Non-blocking Rust-assisted Webtoon vs. Manga classification (metadata + header-only imagesize).
      // Manual per-manga overrides always take precedence and skip auto-switching.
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
            // Non-fatal; natural image onload fallback remains active.
          });
      }

      wakeFloatingControls();
      scheduleToolbarAutoHide();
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
      errorState = formatAppError(err, settingsStore.value.language);
      loadingInitial = false;
    }
  }

  $effect(() => {
    const unregisterBack = router.registerBackInterceptor(() => {
      if (imageMenuTarget !== null) {
        if (!imageActionBusy) imageMenuTarget = null;
        return true;
      }
      if (chapterJumpOpen) {
        chapterJumpOpen = false;
        return true;
      }
      if (quickFloatConfig !== null) {
        quickFloatConfig = null;
        return true;
      }
      if (quickSettingsOpen) {
        quickSettingsOpen = false;
        openQuickCat = null;
        return true;
      }
      if (zoomScale > 1.01) {
        resetZoom();
        return true;
      }
      return false;
    });

    const onVisibilityChange = () => {
      if (document.visibilityState === "hidden") {
        captureCurrentProgressNow();
        void applyKeepScreenOn(false);
      } else {
        void applyKeepScreenOn(behavior.keepScreenOn);
        emitReadingNotification(true, true);
        void deviceEnv.reassertImmersive();
      }
    };

    const onOrientationChanged = () => {
      // Strictly preserve current HUD visibility, page index, chapter, and zoom anchor on rotate.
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
    window.addEventListener("rtmaga:orientation-changed", onOrientationChanged);
    window.addEventListener("resize", onWindowResize, { passive: true });

    return () => {
      closingReader = true;
      loadGeneration += 1;
      inFlightPrimaryChapterKey = null;
      chapterLoadController?.abort();
      chapterLoadController = null;
      void api.cancelChapterFetch(activeChapterRequestId).catch(() => {});
      prefetchingUrls.clear();
      captureCurrentProgressNow(false);
      clearPendingTimers(true, false);
      void api.clearReaderSession().catch(() => {});
      void api.purgeMangaPageCache(mangaId).catch(() => {});
      unregisterBack();
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("rtmaga:orientation-changed", onOrientationChanged);
      window.removeEventListener("resize", onWindowResize);
      applyKeepScreenOn(false);
      void deviceEnv.setOrientationLock("auto");
    };
  });

  // Non-passive TouchEvent listener for reliable 2-finger pinch-to-zoom on Android WebView
  // and touchscreens in Vertical reading mode.
  // Never calls `preventDefault()` for 1-finger touches so native vertical scroll stays 100% smooth.
  $effect(() => {
    const el = scrollEl;
    if (!el) return;

    const onTouchStart = (e: TouchEvent) => {
      cancelVerticalSmoothScroll();
      wakeFloatingControls();
      if (e.touches.length < 2) return;
      if (
        loadingInitial ||
        errorState ||
        lockedChapterInfo ||
        quickSettingsOpen ||
        chapterJumpOpen ||
        quickFloatConfig !== null ||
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
        // 3rd finger lifted while 2 fingers remain: seamlessly re-anchor to remaining pair.
        const t0 = e.touches[0];
        const t1 = e.touches[1];
        beginPinchZoom("touch", t0.clientX, t0.clientY, t1.clientX, t1.clientY, e.target);
        return;
      }
      const remaining = e.touches.length === 1 ? e.touches[0] : null;
      endPinchZoom(remaining ? { x: remaining.clientX, y: remaining.clientY } : null);
    };

    // Keep touchstart passive so Chromium's compositor starts 1-finger scrolls immediately
    // without blocking on the WebView main thread.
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

  async function prefetchNext(nextUrl: string) {
    const normNext = normUrl(nextUrl);
    if (
      prefetched.has(normNext) ||
      prefetchingUrls.has(normNext) ||
      strip.some((c) => normUrl(c.url) === normNext)
    ) {
      return;
    }
    const seq = loadGeneration;
    const signal = chapterLoadController?.signal;
    prefetchingUrls.add(normNext);
    try {
      const data = await api.getChapter(nextUrl, mangaId, "prefetch");
      if (seq === loadGeneration && !signal?.aborted) {
        if (prefetched.size >= 3) {
          const oldestKey = prefetched.keys().next().value;
          if (oldestKey) prefetched.delete(oldestKey);
        }
        prefetched.set(normNext, data);
      }
    } catch {
      // Prefetch errors surface only if user transitions.
    } finally {
      prefetchingUrls.delete(normNext);
    }
  }

  async function appendNextChapter() {
    const tail = lastChapter;
    if (!tail?.next || appendingNext || loadingInitial) return;
    const normNext = normUrl(tail.next);
    if (strip.some((c) => normUrl(c.url) === normNext)) return;

    const seq = loadGeneration;
    appendingNext = true;
    try {
      const nextChap =
        prefetched.get(normNext) ?? (await api.getChapter(tail.next, mangaId, "prefetch"));
      if (seq !== loadGeneration) return;
      prefetched.delete(normNext);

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
      if (shouldIgnoreChapterLoadFailure(err, seq, loadGeneration)) return;
      toasts.push(formatAppError(err, settingsStore.value.language).title, "error");
    } finally {
      if (seq === loadGeneration) {
        appendingNext = false;
      }
    }
  }

  function jumpToChapter(url: string) {
    if (!url) return;
    prefetchingUrls.clear();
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
      // offsetLeft / offsetWidth are exact unscaled layout coordinates unaffected by CSS transform.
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
    // Suppress native WebView contextmenu; unified 450ms PointerEvents long-press owns the action sheet.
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

    // Vertical continuous pinch-to-zoom anchored directly to the 2-finger midpoint.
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
      // Smoothly re-anchor single-finger pan origin and transfer active pointer so lifting one
      // finger transitions directly into smooth single-finger panning.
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
      // Multi-touch pinch-zoom immediately cancels any pending long-press gesture.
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
      quickFloatConfig === null &&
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
    wakeFloatingControls();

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
          // Ignore capture errors on synthetic events.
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
          // Ignore if capture was not set.
        }
      }
    }

    activePointerId = null;
  }

  function executeSingleTap(_clientX: number, _clientY: number) {
    toolbarVisible = !toolbarVisible;
  }

  function executeDoubleTap(clientX: number, clientY: number, target: EventTarget | null) {
    const action = behavior.doubleTapAction;
    if (action === "disabled") return;
    if (action === "toggle_toolbar") {
      toolbarVisible = !toolbarVisible;
      return;
    }
    if (action === "next_page") {
      if (scrollEl) {
        const mult = computeVerticalSpeedMultiplier(behavior.navigationSpeed);
        animateVerticalScrollBy(Math.round(scrollEl.clientHeight * 0.78 * mult));
      }
      return;
    }

    // Focused zoom toggle (`1x <-> 2.0x`): brings the exact tapped point cleanly to viewport center
    // while locking focus onto the zoomed page so `dimUnfocused` and progress tracking stay intact.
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
    // Lock focus immediately onto the exact page the user tapped before the transform animates.
    const tappedPage = findVerticalPageAtPoint(clientY, target);
    if (tappedPage) {
      focusedKeys = new Set([tappedPage.key]);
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
    wakeFloatingControls();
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
    if (quickFloatConfig !== null) {
      quickFloatConfig = null;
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
    if (e.target instanceof HTMLElement && e.target.closest("button, a, select, input")) {
      return;
    }
    if (lockedChapterInfo) {
      return;
    }
    // Ignore drags/scroll gestures (> 14px movement to allow slight mobile finger jitter).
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

  async function handleManualVerify(targetUrl?: string) {
    const target = targetUrl || errorState?.blockedUrl || chapterUrl;
    if (!target || verifyingBlocked) return;
    verifyingBlocked = true;
    try {
      toasts.push(t.toastOpeningVerify, "info", 4500);
      await api.openManualVerification(target);
      toasts.push(t.toastVerifyDone, "success");
      await loadInitial(chapterUrl, initialScrollRatio, initialPageIndex);
    } catch (err) {
      errorState = formatAppError(err, settingsStore.value.language);
    } finally {
      verifyingBlocked = false;
    }
  }

  async function handleBrowserLogin(targetUrl: string) {
    const target = targetUrl || chapterUrl;
    if (!target || loggingIn) return;
    loggingIn = true;
    try {
      toasts.push(t.errActionOpeningLogin, "info", 4500);
      const outcome = await api.openBrowserLoginSession(target);
      if (outcome.cookiesSynced) {
        toasts.push(t.toastLoginSynced, "success");
        await loadInitial(chapterUrl, initialScrollRatio, initialPageIndex);
      } else {
        toasts.push(t.toastLoginExternalOpened, "info", 4500);
      }
    } catch (err) {
      errorState = formatAppError(err, settingsStore.value.language);
    } finally {
      loggingIn = false;
    }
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

    // Vertical / Webtoon mode: frame-rate-independent damped smooth scroll for both
    // discrete mouse wheel (pixel/line/page modes) and high-precision trackpads.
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

  // Strict READ phase for coalesced vertical scroll frame (zero DOM or state writes).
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
        ? readVerticalFocusSnapshot(scrollEl, scrollEl.getBoundingClientRect(), top)
        : null;
    return { top, clientHeight, scrollHeight, sections, focusSnap };
  }

  // Strict WRITE phase for coalesced vertical scroll frame (zero DOM reads).
  function applyVerticalScrollFrame(snap: VerticalScrollReadSnapshot | null) {
    if (!snap || strip.length === 0 || loadingInitial || resizeAnchorActive) return;

    const suppressHide = scrubbing || Date.now() < suppressAutoHideUntil;
    const { top, clientHeight, scrollHeight, sections, focusSnap } = snap;
    const delta = top - lastScrollOffset;
    showScrollTopBtn = top > 320;

    if (!restoredInitialScroll && restoreTimer !== null && Math.abs(delta) > 15) {
      isUserScrollingBeforeRestore = true;
      window.clearTimeout(restoreTimer);
      restoreTimer = null;
      restoredInitialScroll = true;
    }

    // Part 2.4: Scrolling downward automatically fades out reader toolbars & popovers;
    // scrolling/swiping upward does NOT open the reader controls (single-tap toggles them).
    if (!suppressHide && delta > 14 && top > 64) {
      toolbarVisible = false;
      quickSettingsOpen = false;
      openQuickCat = null;
      quickFloatConfig = null;
      chapterJumpOpen = false;
    }
    lastScrollOffset = top;

    // Scale-correct scroll offset against unscaled `offsetTop`/`offsetHeight` when zoomed.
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

    // Apply focus + smoothstep dim scrims from the same frame's READ snapshot (zero re-read).
    if (focusSnap) {
      applyVerticalFocusSnapshot(focusSnap, resolvedActiveUrl);
    }

    if (currentSection && restoredInitialScroll && resolvedChap) {
      if (chapterChanged) {
        if (behavior.autoMarkReadOnOpen && !resolvedChapLocked) {
          markChapterReadLocalAndRemote(resolvedChap.url);
        }
        // Reclaim disk storage for earlier finished chapters (2+ chapters behind active view).
        for (let i = 0; i <= resolvedChapIdx - 2; i += 1) {
          const oldChap = strip[i];
          if (oldChap) purgeFinishedChapterCache(oldChap.url);
        }
      }
      if (!resolvedChapLocked) {
        const secHeight = Math.max(1, currentSection.offsetHeight - unscaledVpH);
        const ratio = Math.min(1, Math.max(0, (unscaledTop - currentSection.offsetTop) / secHeight));

        scheduleSaveProgress(resolvedChap.url, resolvedChap.name, ratio, focusedPageIdx);

        if (ratio >= 0.85) {
          markChapterReadLocalAndRemote(resolvedChap.url);
        }
      }
    }

    if (!restoredInitialScroll || appendingNext) return;
    const remaining = scrollHeight - (top + clientHeight);
    const tail = lastChapter;
    if (tail?.next && !isChapterAccessLocked(tail)) {
      const progressAll = (top + clientHeight) / Math.max(1, scrollHeight);
      if (progressAll >= 0.7) {
        void prefetchNext(tail.next);
      }
      if (readerSettings.autoNextChapter && remaining < 1400) {
        void appendNextChapter();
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
    wakeFloatingControls();
    scheduleScrollFrame();
  }

  function scheduleSaveProgress(url: string, name: string, ratio: number, pageIndex: number) {
    pendingProgress = { mangaId, url, name, ratio, pageIndex };
    emitReadingNotification(!closingReader, false, ratio, pageIndex);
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
      // Ignore error.
    }
  }

  async function setOrientationLockDirect(next: OrientationLockMode) {
    updateMangaReaderSettings((r) => {
      r.orientationLock = next;
    });
    await deviceEnv.setOrientationLock(next);
    const label =
      next === "portrait"
        ? t.orientationPortrait
        : next === "landscape"
          ? t.orientationLandscape
          : t.orientationAuto;
    toasts.push(label, "info", 1600);
  }

  async function cycleOrientationLock() {
    const order: OrientationLockMode[] = ["auto", "portrait", "landscape"];
    const curr = readerSettings.orientationLock;
    const next = order[(order.indexOf(curr) + 1) % order.length];
    await setOrientationLockDirect(next);
  }

  function toggleQuickSettings() {
    if (!popoverGuard.canAct()) return;
    popoverGuard.lock();
    const opening = !quickSettingsOpen;
    quickSettingsOpen = opening;
    openQuickCat = null;
    if (opening) {
      chapterJumpOpen = false;
      quickFloatConfig = null;
    }
    wakeFloatingControls();
  }

  function toggleChapterJump() {
    if (!popoverGuard.canAct()) return;
    popoverGuard.lock();
    chapterJumpOpen = !chapterJumpOpen;
    quickSettingsOpen = false;
    openQuickCat = null;
    quickFloatConfig = null;
    wakeFloatingControls();
  }

  function openFullSettings(section: SettingsSection) {
    quickSettingsOpen = false;
    openQuickCat = null;
    quickFloatConfig = null;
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

  const allFloatingScreens: FloatingScreenKey[] = [
    "home",
    "sources",
    "browse",
    "bookmarks",
    "history",
    "manga",
    "reader",
    "settings",
  ];

  function floatingScreenLabel(key: FloatingScreenKey): string {
    switch (key) {
      case "home":
        return t.navHome;
      case "sources":
        return t.navSources;
      case "browse":
        return t.floatingScreenBrowse;
      case "bookmarks":
        return t.navBookmarks;
      case "history":
        return t.navHistory;
      case "manga":
        return t.floatingScreenManga;
      case "reader":
        return t.floatingScreenReader;
      case "settings":
        return t.navSettings;
    }
  }

  function toggleScrollTopScreen(screen: FloatingScreenKey) {
    settingsStore.update((d) => {
      const list = d.floating.scrollToTopScreens;
      if (list.includes(screen)) {
        d.floating.scrollToTopScreens = list.filter((x) => x !== screen);
      } else {
        d.floating.scrollToTopScreens = [...list, screen];
      }
    });
  }

  async function exitReader() {
    closingReader = true;
    flushPendingMangaSettings();
    captureCurrentProgressNow(false);
    await flushPendingProgress(false);
    await api.clearReaderSession().catch(() => {});
    // Reclaim transient chapter page cache immediately on exit while keeping cover & settings.
    void api.purgeMangaPageCache(mangaId).catch(() => {});
    applyKeepScreenOn(false);
    if (!router.goBack()) {
      router.goManga(mangaId);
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
</script>

<div
  class="relative flex h-full w-full flex-col overflow-hidden"
  style="background-color: {readerBackdrop()};"
>
  <!-- Top Auto-Hide Toolbar (frosted glass, GPU transform/opacity only; Back tracks active One-Handed thumb side) -->
  <header
    data-hud-hidden={!toolbarVisible ? "true" : undefined}
    class="reader-top-bar reader-chrome-transition glass-chrome fixed top-0 right-0 left-0 z-30 flex items-center justify-between gap-2 border-b px-3 py-2 sm:px-4 {oneHandedMode === 'right'
      ? 'flex-row-reverse'
      : ''}"
    style="padding-top: calc(0.5rem + var(--safe-top)); padding-left: max(0.75rem, var(--safe-left)); padding-right: max(0.75rem, var(--safe-right)); border-color: var(--border); opacity: {toolbarVisible
      ? 1
      : 0}; visibility: {toolbarVisible ? 'visible' : 'hidden'}; pointer-events: {toolbarVisible
      ? 'auto'
      : 'none'}; transform: translate3d(0, {toolbarVisible ? '0px' : '-10px'}, 0);"
  >
    <div class="flex min-w-0 items-center gap-1.5 sm:gap-2 {oneHandedMode === 'right' ? 'flex-row-reverse' : ''}">
      <button
        type="button"
        onclick={exitReader}
        class="reader-top-btn gpu-press touch-target inline-flex min-h-[38px] shrink-0 items-center justify-center gap-1 rounded-xl px-2 py-1.5 text-sm font-medium hover:opacity-80 sm:px-2.5"
        title={t.backTooltip}
      >
        <ArrowLeft size={17} />
        <span class="hidden sm:inline">{t.back}</span>
      </button>

      <div
        class="min-w-0 {oneHandedMode === 'right' ? 'border-r pr-2 text-right sm:pr-2.5' : 'border-l pl-2 sm:pl-2.5'}"
        style="border-color: var(--border);"
      >
        <div class="flex items-center gap-1.5 {oneHandedMode === 'right' ? 'justify-end' : ''}">
          <div class="truncate text-sm font-semibold">{manga?.title ?? t.readingFallback}</div>
          {#if isAutoWebtoonActive}
            <span
              transition:badgePop|local
              class="hidden shrink-0 items-center gap-1 rounded-full px-1.5 py-0.5 text-[10px] font-medium sm:inline-flex"
              style="background-color: var(--accent-soft); color: var(--accent);"
              title={t.autoWebtoonBadge}
            >
              <Sparkles size={10} />
              Webtoon
            </span>
          {:else if isAutoMangaActive}
            <span
              transition:badgePop|local
              class="hidden shrink-0 items-center gap-1 rounded-full px-1.5 py-0.5 text-[10px] font-medium sm:inline-flex"
              style="background-color: var(--accent-soft); color: var(--accent);"
            >
              <Sparkles size={10} />
              {t.a11yAutoMangaBadge}
            </span>
          {/if}
        </div>
        <div class="flex items-center gap-1.5 truncate text-xs" style="color: var(--text-muted);">
          <span class="truncate">
            {activeChapter?.name ?? activeChapterRef?.name ?? ""}
            {#if totalPages > 0}
              Â· {focusedPageIdx + 1} / {totalPages}
            {/if}
          </span>
          <ChapterAccessBadge
            accessState={activeChapter?.accessState ?? activeChapterRef?.accessState}
            waitFreeAt={activeChapter?.waitFreeAt ?? activeChapterRef?.waitFreeAt}
            compact
          />
        </div>
      </div>
    </div>

    <div class="flex shrink-0 items-center gap-1 {oneHandedMode === 'right' ? 'flex-row-reverse' : ''}">
      {#if zoomScale > 1.01}
        <span transition:badgePop|local class="inline-flex">
          <button
            type="button"
            onclick={() => resetZoom()}
            class="reader-top-btn gpu-press touch-target inline-flex min-h-[38px] items-center gap-1 rounded-xl border px-2 py-1.5 text-xs font-semibold sm:px-2.5"
            style="border-color: var(--accent); background-color: var(--accent-soft); color: var(--accent);"
            title={t.readerResetZoom}
          >
            <ZoomOut size={14} />
            <span>1x</span>
          </button>
        </span>
      {/if}

      {#if manga && manga.chapters.length > 0}
        <button
          type="button"
          onclick={toggleChapterJump}
          class="reader-top-btn gpu-press touch-target inline-flex min-h-[38px] items-center justify-center gap-1 rounded-xl border px-2 py-1.5 text-xs font-medium sm:px-2.5"
          style="border-color: {chapterJumpOpen
            ? 'var(--accent)'
            : 'var(--border)'}; background-color: {chapterJumpOpen
            ? 'var(--accent-soft)'
            : 'var(--surface)'}; color: {chapterJumpOpen ? 'var(--accent)' : 'var(--text)'};"
          title={t.quickChapterJump}
        >
          <List size={15} />
          <span class="hidden sm:inline">{t.chaptersBtn}</span>
        </button>
      {/if}

      {#if manga}
        <button
          type="button"
          onclick={toggleBookmark}
          class="reader-top-btn gpu-press touch-target flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl border"
          style="border-color: var(--border); background-color: {manga.bookmarked
            ? 'var(--accent-soft)'
            : 'var(--surface)'}; color: {manga.bookmarked ? 'var(--accent)' : 'var(--text)'};"
          title={manga.bookmarked ? t.bookmarkRemove : t.bookmarkAdd}
          aria-label={manga.bookmarked ? t.bookmarkRemove : t.bookmarkAdd}
        >
          {#key manga.bookmarked}
            <span in:badgePop|local={{ duration: 150, start: 0.68 }} class="inline-flex">
              <Bookmark size={16} fill={manga.bookmarked ? "currentColor" : "none"} />
            </span>
          {/key}
        </button>
      {/if}

      <button
        type="button"
        onclick={toggleQuickSettings}
        class="reader-top-btn gpu-press touch-target flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl border"
        style="border-color: var(--border); background-color: {quickSettingsOpen
          ? 'var(--accent-soft)'
          : 'var(--surface)'}; color: {quickSettingsOpen ? 'var(--accent)' : 'var(--text)'};"
        title={t.quickSettingsTooltip}
        aria-label={t.quickSettingsTooltip}
      >
        <SlidersHorizontal size={16} />
      </button>
    </div>
  </header>

  <!-- Reader Overlay Backdrop (PC + Mobile visual parity; GPU-only scrim above chrome z-30) -->
  {#if chapterJumpOpen || quickSettingsOpen || quickFloatConfig !== null}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local={{ duration: isCompactMobile ? 200 : 175 }}
      onclick={closeReaderOverlays}
      class={isCompactMobile
        ? "modal-backdrop fixed inset-0 z-[38]"
        : "fixed inset-0 z-[38] bg-black/22"}
    ></div>
  {/if}

  <!-- Quick Chapter Jump (Thumb-Reachable Bottom Sheet on <768px, Frosted Popover on >=768px) -->
  {#if chapterJumpOpen && manga}
    <div
      transition:adaptiveReaderPanel|local={{ isMobile: isCompactMobile }}
      class={isCompactMobile
        ? "glass-chrome fixed right-0 bottom-0 left-0 z-40 flex max-h-[min(78dvh,calc(var(--app-height,100dvh)-1rem-var(--safe-top)-var(--ime-bottom)))] w-full flex-col gap-2.5 overscroll-contain rounded-t-3xl border-t px-4 pt-1 pb-4 text-xs"
        : "reader-quick-popover glass-chrome fixed z-40 flex max-h-[calc(var(--app-height,100dvh)-4.75rem-var(--safe-top)-var(--safe-bottom)-var(--ime-bottom))] w-80 max-w-[calc(100dvw-1.5rem-var(--safe-left)-var(--safe-right))] flex-col gap-2.5 overscroll-contain rounded-2xl border p-3.5 text-xs"}
      style={isCompactMobile
        ? "padding-bottom: max(1rem, var(--safe-bottom)); padding-left: max(1rem, var(--safe-left)); padding-right: max(1rem, var(--safe-right)); border-color: var(--border); box-shadow: var(--shadow-lg);"
        : `top: calc(3.75rem + var(--safe-top)); ${oneHandedMode === "left" ? "left: max(0.75rem, var(--safe-left));" : "right: max(0.75rem, var(--safe-right));"} border-color: var(--border); box-shadow: var(--shadow-lg);`}
    >
      {#if isCompactMobile}
        <div class="sheet-handle" aria-hidden="true"></div>
      {/if}
      <div class="flex items-center justify-between font-semibold">
        <span>{t.quickChapterJump}</span>
        <div class="flex items-center gap-2">
          <span style="color: var(--text-muted);">{t.chapterCount(manga.chapters.length)}</span>
          {#if isCompactMobile}
            <button
              type="button"
              onclick={closeReaderOverlays}
              class="gpu-press flex h-8 w-8 items-center justify-center rounded-xl opacity-75 hover:opacity-100"
              aria-label={t.cancel}
            >
              <X size={16} />
            </button>
          {/if}
        </div>
      </div>
      <div
        class="flex min-h-[40px] shrink-0 items-center gap-2 rounded-xl border px-3 py-1.5"
        style="background-color: var(--surface-subtle); border-color: var(--border);"
      >
        <Search size={14} style="color: var(--text-muted);" />
        <input
          type="text"
          bind:value={chapterJumpQuery}
          placeholder={t.filterChapters}
          class="w-full bg-transparent text-xs outline-none"
        />
      </div>
      <div class="flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto pr-0.5">
        {#each filteredJumpChapters() as ch (ch.url)}
          {@const isCurrent = normUrl(ch.url) === normUrl(activeUrl)}
          {@const isRestricted = (ch.accessState ?? "free") !== "free"}
          <button
            type="button"
            onclick={() => jumpToChapter(ch.url)}
            class="gpu-press flex min-h-[44px] items-center justify-between gap-2 rounded-xl px-3 py-2 text-left hover:opacity-95 sm:min-h-[36px]"
            style="background-color: {isCurrent
              ? 'var(--accent-soft)'
              : 'var(--surface-subtle)'}; color: {isCurrent
              ? 'var(--accent)'
              : ch.read || isRestricted
                ? 'var(--text-muted)'
                : 'var(--text)'}; opacity: {!isCurrent && ch.read ? 0.58 : 1};"
          >
            <span class="min-w-0 truncate font-medium">{ch.name}</span>
            <div class="flex shrink-0 items-center gap-1.5">
              <ChapterAccessBadge
                accessState={ch.accessState}
                waitFreeAt={ch.waitFreeAt}
                compact
              />
              {#if ch.read}
                <Check size={14} class="shrink-0 opacity-75" />
              {/if}
            </div>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <!-- Quick Reader Settings (Thumb-Reachable Bottom Sheet on <768px, Frosted Popover on >=768px) -->
  {#if quickSettingsOpen}
    <div
      transition:adaptiveReaderPanel|local={{ isMobile: isCompactMobile }}
      role="dialog"
      tabindex="-1"
      onpointerdown={(e) => e.stopPropagation()}
      ontouchstart={(e) => {
        e.stopPropagation();
        wakeFloatingControls();
      }}
      onwheel={(e) => e.stopPropagation()}
      class={isCompactMobile
        ? "glass-chrome fixed right-0 bottom-0 left-0 z-40 flex max-h-[min(82dvh,calc(var(--app-height,100dvh)-1rem-var(--safe-top)-var(--ime-bottom)))] w-full flex-col gap-2.5 overflow-y-auto overscroll-contain touch-pan-y rounded-t-3xl border-t px-4 pt-1 pb-4 text-xs"
        : "reader-quick-popover glass-chrome fixed z-40 flex max-h-[calc(var(--app-height,100dvh)-4.75rem-var(--safe-top)-var(--safe-bottom)-var(--ime-bottom))] w-80 max-w-[calc(100dvw-1.5rem-var(--safe-left)-var(--safe-right))] flex-col gap-2.5 overflow-y-auto overscroll-contain touch-pan-y rounded-2xl border p-3.5 text-xs"}
      style={isCompactMobile
        ? "padding-bottom: max(1rem, var(--safe-bottom)); padding-left: max(1rem, var(--safe-left)); padding-right: max(1rem, var(--safe-right)); border-color: var(--border); box-shadow: var(--shadow-lg); -webkit-overflow-scrolling: touch;"
        : `top: calc(3.75rem + var(--safe-top)); ${oneHandedMode === "left" ? "left: max(0.75rem, var(--safe-left));" : "right: max(0.75rem, var(--safe-right));"} border-color: var(--border); box-shadow: var(--shadow-lg); -webkit-overflow-scrolling: touch;`}
    >
      {#if isCompactMobile}
        <div class="sheet-handle" aria-hidden="true"></div>
      {/if}
      <div class="flex shrink-0 items-center justify-between gap-2 pb-0.5">
        <span class="font-semibold">{t.readerSection}</span>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={() => openFullSettings("reader")}
            class="gpu-press inline-flex min-h-[32px] items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-medium hover:opacity-85"
            style="background-color: var(--accent-soft); color: var(--accent);"
          >
            <ExternalLink size={11} />
            <span>{t.openFullSettingsBtn}</span>
          </button>
          {#if isCompactMobile}
            <button
              type="button"
              onclick={closeReaderOverlays}
              class="gpu-press flex h-8 w-8 items-center justify-center rounded-xl opacity-75 hover:opacity-100"
              aria-label={t.cancel}
            >
              <X size={16} />
            </button>
          {/if}
        </div>
      </div>

      {#if hasCustomMangaSettings || isAutoWebtoonActive || isAutoMangaActive || effectiveOverride !== null}
        <div
          transition:collapseReveal|local
          class="flex shrink-0 items-center justify-between gap-2 rounded-xl border px-3 py-2"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <span class="font-medium" style="color: var(--text);">
            {hasCustomMangaSettings || effectiveOverride !== null
              ? t.perMangaSettingsBadge
              : isAutoWebtoonActive
                ? t.autoWebtoonBadge
                : t.a11yAutoMangaBadge}
          </span>
          {#if hasCustomMangaSettings || effectiveOverride !== null}
            <button
              type="button"
              onclick={resetToAutoMode}
              class="gpu-press inline-flex shrink-0 items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium"
              style="background-color: var(--accent-soft); color: var(--accent);"
            >
              <RotateCcw size={11} />
              {t.resetMangaSettingsBtn}
            </button>
          {/if}
        </div>
      {/if}

      <!-- Category 1: Layout & Spacing -->
      <div class="shrink-0 overflow-hidden rounded-xl border" style="border-color: var(--border); background-color: var(--surface-subtle);">
        <button
          type="button"
          onclick={() => (openQuickCat = openQuickCat === "layout" ? null : "layout")}
          aria-expanded={openQuickCat === "layout"}
          class="gpu-press flex w-full items-center justify-between gap-2 px-3 py-2.5 text-left font-medium"
        >
          <div class="min-w-0">
            <div class="font-semibold">{t.readerCatLayout}</div>
            <div class="truncate text-[10px]" style="color: var(--text-muted);">
              {effectiveNoGap ? t.noGapModeLabel : `${effectiveVerticalGapPx}px`}
            </div>
          </div>
          <ChevronDown
            size={15}
            class="chevron-rot shrink-0 opacity-70"
            data-open={openQuickCat === "layout" ? "true" : "false"}
          />
        </button>

        {#if openQuickCat === "layout"}
          <div
            transition:collapseReveal|local
            class="flex flex-col gap-3 border-t p-3"
            style="border-color: var(--border); background-color: var(--surface);"
          >
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-1.5">
                <span class="font-medium">{t.noGapModeLabel}</span>
                {#if isAutoWebtoonActive && !vCfg.noGapMode}
                  <span
                    class="rounded px-1.5 py-0.5 text-[10px] font-medium"
                    style="background-color: var(--accent-soft); color: var(--accent);"
                  >
                    {t.noGapWebtoonHint}
                  </span>
                {/if}
              </div>
              <SquishSwitch
                size="sm"
                checked={effectiveNoGap}
                ariaLabel={t.noGapModeLabel}
                onchange={toggleNoGap}
              />
            </div>

            {#if !effectiveNoGap}
              <div transition:collapseReveal|local class="flex flex-col gap-1">
                <div class="flex items-center justify-between">
                  <span class="font-medium">{t.gapLabel(vCfg.pageGapPx)}</span>
                </div>
                <input
                  type="range"
                  min="0"
                  max="48"
                  step="2"
                  value={vCfg.pageGapPx}
                  oninput={(e) => setVerticalGapPx(Number(e.currentTarget.value))}
                  class="w-full"
                />
              </div>
            {/if}

            <div class="flex items-center justify-between">
              <span class="font-medium">{t.autoAppendNext}</span>
              <SquishSwitch
                size="sm"
                checked={readerSettings.autoNextChapter}
                ariaLabel={t.autoAppendNext}
                onchange={toggleAutoNext}
              />
            </div>
          </div>
        {/if}
      </div>

      <!-- Category 2: Display & Visuals -->
      <div class="shrink-0 overflow-hidden rounded-xl border" style="border-color: var(--border); background-color: var(--surface-subtle);">
        <button
          type="button"
          onclick={() => (openQuickCat = openQuickCat === "display" ? null : "display")}
          aria-expanded={openQuickCat === "display"}
          class="gpu-press flex w-full items-center justify-between gap-2 px-3 py-2.5 text-left font-medium"
        >
          <div class="min-w-0">
            <div class="font-semibold">{t.readerCatDisplay}</div>
            <div class="truncate text-[10px]" style="color: var(--text-muted);">
              {readerSettings.readerBg === "dark"
                ? t.bgDark
                : readerSettings.readerBg === "light"
                  ? t.bgLight
                  : t.bgAppTheme}
            </div>
          </div>
          <ChevronDown
            size={15}
            class="chevron-rot shrink-0 opacity-70"
            data-open={openQuickCat === "display" ? "true" : "false"}
          />
        </button>

        {#if openQuickCat === "display"}
          <div
            transition:collapseReveal|local
            class="flex flex-col gap-3 border-t p-3"
            style="border-color: var(--border); background-color: var(--surface);"
          >
            <div class="flex flex-col gap-1.5">
              <span class="font-medium">{t.readerBg}</span>
              <div class="grid grid-cols-3 gap-1.5">
                {#each [["dark", t.bgDark], ["light", t.bgLight], ["follow_theme", t.bgAppTheme]] as [val, label] (val)}
                  <button
                    type="button"
                    onclick={() => setReaderBg(val as ReaderBg)}
                    class="gpu-press min-w-0 truncate rounded-lg border px-1.5 py-1.5 font-medium"
                    style="border-color: {readerSettings.readerBg === val
                      ? 'var(--accent)'
                      : 'var(--border)'}; background-color: {readerSettings.readerBg === val
                      ? 'var(--accent-soft)'
                      : 'var(--surface-subtle)'}; color: {readerSettings.readerBg === val
                      ? 'var(--accent)'
                      : 'var(--text)'};"
                  >
                    {label}
                  </button>
                {/each}
              </div>
            </div>

            <div class="flex flex-col gap-1.5">
              <div class="flex items-center justify-between">
                <span class="font-medium">{t.dimUnfocusedLabel}</span>
                <SquishSwitch
                  size="sm"
                  checked={vCfg.dimUnfocused}
                  ariaLabel={t.dimUnfocusedLabel}
                  onchange={toggleDim}
                />
              </div>
              {#if vCfg.dimUnfocused}
                {@const dimPct = vCfg.dimLevel}
                <div transition:collapseReveal|local class="flex items-center gap-2">
                  <input
                    type="range"
                    min="0"
                    max="100"
                    step="5"
                    value={dimPct}
                    oninput={(e) => setDimLevel(Number(e.currentTarget.value))}
                    class="w-full"
                  />
                  <span class="w-9 text-right" style="color: var(--text-muted);">{dimPct}%</span>
                </div>
              {/if}
            </div>
          </div>
        {/if}
      </div>

      <!-- Category 3: Controls & Behavior -->
      <div class="shrink-0 overflow-hidden rounded-xl border" style="border-color: var(--border); background-color: var(--surface-subtle);">
        <button
          type="button"
          onclick={() => (openQuickCat = openQuickCat === "controls" ? null : "controls")}
          aria-expanded={openQuickCat === "controls"}
          class="gpu-press flex w-full items-center justify-between gap-2 px-3 py-2.5 text-left font-medium"
        >
          <div class="min-w-0">
            <div class="font-semibold">{t.readerCatControls}</div>
            <div class="truncate text-[10px]" style="color: var(--text-muted);">
              {behavior.keepScreenOn ? t.keepScreenOnLabel : t.skipBrokenImagesLabel}
            </div>
          </div>
          <ChevronDown
            size={15}
            class="chevron-rot shrink-0 opacity-70"
            data-open={openQuickCat === "controls" ? "true" : "false"}
          />
        </button>

        {#if openQuickCat === "controls"}
          <div
            transition:collapseReveal|local
            class="flex flex-col gap-3 border-t p-3"
            style="border-color: var(--border); background-color: var(--surface);"
          >
            {#if deviceEnv.isMobile}
              <div class="flex flex-col gap-1.5">
                <div class="flex items-center gap-1.5 font-medium">
                  <Hand size={13} style="color: var(--accent);" />
                  <span>{t.a11yOneHandedTitle}</span>
                </div>
                <div class="grid grid-cols-3 gap-1.5" role="radiogroup" aria-label={t.a11yOneHandedTitle}>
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
                      onclick={() =>
                        settingsStore.update((d) => {
                          d.accessibility.oneHandedMode = mode as OneHandedMode;
                        })}
                      class="gpu-press flex min-h-[36px] items-center justify-center gap-1 rounded-lg border px-2 py-1 font-medium"
                      style="border-color: {active ? 'var(--accent)' : 'var(--border)'}; background-color: {active
                        ? 'var(--accent-soft)'
                        : 'var(--surface-subtle)'}; color: {active ? 'var(--accent)' : 'var(--text)'};"
                    >
                      {#if mode === "left"}
                        <PanelLeft size={12} />
                      {:else if mode === "right"}
                        <PanelRight size={12} />
                      {:else}
                        <Smartphone size={12} />
                      {/if}
                      <span class="truncate">{label}</span>
                    </button>
                  {/each}
                </div>
              </div>
            {/if}

            <div class="flex items-center justify-between">
              <span class="font-medium">{t.keepScreenOnLabel}</span>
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

            <div class="flex items-center justify-between">
              <span class="font-medium">{t.skipBrokenImagesLabel}</span>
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

            <div class="flex flex-col gap-1">
              <div class="flex items-center justify-between">
                <span class="font-medium">{t.navigationSpeedLabel(behavior.navigationSpeed)}</span>
              </div>
              <input
                type="range"
                min="1"
                max="10"
                step="1"
                value={behavior.navigationSpeed}
                oninput={(e) => setNavigationSpeed(Number(e.currentTarget.value))}
                class="w-full"
              />
            </div>
          </div>
        {/if}
      </div>
    </div>
  {/if}

  <!-- Long-Press Contextual Configuration Panel (Bottom Sheet on <768px, Frosted Popover on >=768px) -->
  {#if quickFloatConfig !== null}
    <div
      transition:adaptiveReaderPanel|local={{ isMobile: isCompactMobile }}
      role="dialog"
      tabindex="-1"
      onpointerdown={(e) => e.stopPropagation()}
      ontouchstart={(e) => {
        e.stopPropagation();
        wakeFloatingControls();
      }}
      onwheel={(e) => e.stopPropagation()}
      class={isCompactMobile
        ? "glass-chrome fixed right-0 bottom-0 left-0 z-40 flex max-h-[min(80dvh,calc(var(--app-height,100dvh)-1rem-var(--safe-top)-var(--ime-bottom)))] w-full flex-col gap-3 overflow-y-auto overscroll-contain touch-pan-y rounded-t-3xl border-t px-4 pt-1 pb-4 text-xs"
        : "reader-quick-popover glass-chrome fixed z-40 flex max-h-[calc(var(--app-height,100dvh)-4.75rem-var(--safe-top)-var(--safe-bottom)-var(--ime-bottom))] w-80 max-w-[calc(100dvw-1.5rem-var(--safe-left)-var(--safe-right))] flex-col gap-3 overflow-y-auto overscroll-contain touch-pan-y rounded-2xl border p-4 text-xs"}
      style={isCompactMobile
        ? "padding-bottom: max(1rem, var(--safe-bottom)); padding-left: max(1rem, var(--safe-left)); padding-right: max(1rem, var(--safe-right)); border-color: var(--border); box-shadow: var(--shadow-lg); -webkit-overflow-scrolling: touch;"
        : `top: calc(3.75rem + var(--safe-top)); ${oneHandedMode === "left" ? "left: max(0.75rem, var(--safe-left));" : "right: max(0.75rem, var(--safe-right));"} border-color: var(--border); box-shadow: var(--shadow-lg); -webkit-overflow-scrolling: touch;`}
    >
      {#if isCompactMobile}
        <div class="sheet-handle" aria-hidden="true"></div>
      {/if}
      <div class="flex shrink-0 items-center justify-between gap-2">
        <span class="font-semibold">
          {quickFloatConfig === "scrollToTop"
            ? t.scrollTopQuickConfigTitle
            : t.orientationQuickConfigTitle}
        </span>
        <button
          type="button"
          onclick={() => (quickFloatConfig = null)}
          class="gpu-press rounded-lg p-1 opacity-70 hover:opacity-100"
          aria-label={t.cancel}
        >
          <X size={14} />
        </button>
      </div>

      {#if quickFloatConfig === "orientationLock"}
        <div class="flex shrink-0 flex-col gap-1.5">
          <span class="font-medium">{t.orientationCurrentMode}</span>
          <div class="grid grid-cols-3 gap-1.5">
            {#each [["auto", t.orientationAuto], ["portrait", t.orientationPortrait], ["landscape", t.orientationLandscape]] as [val, label] (val)}
              <button
                type="button"
                onclick={() => void setOrientationLockDirect(val as OrientationLockMode)}
                class="gpu-press rounded-lg border py-1.5 font-medium"
                style="border-color: {readerSettings.orientationLock === val
                  ? 'var(--accent)'
                  : 'var(--border)'}; background-color: {readerSettings.orientationLock === val
                  ? 'var(--accent-soft)'
                  : 'var(--surface-subtle)'}; color: {readerSettings.orientationLock === val
                  ? 'var(--accent)'
                  : 'var(--text)'};"
              >
                {label}
              </button>
            {/each}
          </div>
        </div>

        <div class="flex shrink-0 items-center justify-between">
          <span class="font-medium">{t.buttonVisibilityLabel}</span>
          <SquishSwitch
            size="sm"
            checked={settingsStore.value.floating.showOrientationLock}
            ariaLabel={t.buttonVisibilityLabel}
            onchange={(checked) => {
              settingsStore.update((d) => (d.floating.showOrientationLock = checked));
            }}
          />
        </div>

        <div class="flex shrink-0 flex-col gap-1.5">
          <span class="font-medium">{t.floatingPositionLabel}</span>
          <div class="flex min-w-0 items-center gap-2">
            {#each [["left", t.floatingEdgeLeft], ["right", t.floatingEdgeRight]] as [edge, label] (edge)}
              <button
                type="button"
                onclick={() =>
                  settingsStore.update((d) => (d.floating.orientationLock.edge = edge as FloatingEdge))}
                class="gpu-press shrink-0 rounded-lg border px-2 py-1 font-medium"
                style="border-color: {settingsStore.value.floating.orientationLock.edge === edge
                  ? 'var(--accent)'
                  : 'var(--border)'}; background-color: {settingsStore.value.floating.orientationLock.edge === edge
                  ? 'var(--accent-soft)'
                  : 'var(--surface-subtle)'}; color: {settingsStore.value.floating.orientationLock.edge === edge
                  ? 'var(--accent)'
                  : 'var(--text)'};"
              >
                {label}
              </button>
            {/each}
            <input
              type="range"
              min="15"
              max="88"
              step="1"
              value={settingsStore.value.floating.orientationLock.verticalPercent}
              oninput={(e) => {
                const v = Number(e.currentTarget.value);
                settingsStore.update((d) => (d.floating.orientationLock.verticalPercent = v), 100);
              }}
              class="min-w-0 flex-1"
            />
            <span class="w-8 shrink-0 text-right tabular-nums" style="color: var(--text-muted);">
              {settingsStore.value.floating.orientationLock.verticalPercent}%
            </span>
          </div>
        </div>
      {:else}
        <div class="flex shrink-0 flex-col gap-1.5">
          <span class="font-medium">{t.floatingScrollTopScreens}</span>
          <div class="flex flex-wrap gap-1.5">
            {#each allFloatingScreens as screen (screen)}
              {@const active = settingsStore.value.floating.scrollToTopScreens.includes(screen)}
              <button
                type="button"
                onclick={() => toggleScrollTopScreen(screen)}
                class="gpu-press rounded-lg border px-2.5 py-1 font-medium"
                style="border-color: {active
                  ? 'var(--accent)'
                  : 'var(--border)'}; background-color: {active
                  ? 'var(--accent-soft)'
                  : 'var(--surface-subtle)'}; color: {active ? 'var(--accent)' : 'var(--text)'};"
              >
                {floatingScreenLabel(screen)}
              </button>
            {/each}
          </div>
        </div>

        <div class="flex shrink-0 flex-col gap-1.5">
          <span class="font-medium">{t.floatingPositionLabel}</span>
          <div class="flex min-w-0 items-center gap-2">
            {#each [["left", t.floatingEdgeLeft], ["right", t.floatingEdgeRight]] as [edge, label] (edge)}
              <button
                type="button"
                onclick={() =>
                  settingsStore.update((d) => (d.floating.scrollToTop.edge = edge as FloatingEdge))}
                class="gpu-press shrink-0 rounded-lg border px-2 py-1 font-medium"
                style="border-color: {settingsStore.value.floating.scrollToTop.edge === edge
                  ? 'var(--accent)'
                  : 'var(--border)'}; background-color: {settingsStore.value.floating.scrollToTop.edge === edge
                  ? 'var(--accent-soft)'
                  : 'var(--surface-subtle)'}; color: {settingsStore.value.floating.scrollToTop.edge === edge
                  ? 'var(--accent)'
                  : 'var(--text)'};"
              >
                {label}
              </button>
            {/each}
            <input
              type="range"
              min="15"
              max="88"
              step="1"
              value={settingsStore.value.floating.scrollToTop.verticalPercent}
              oninput={(e) => {
                const v = Number(e.currentTarget.value);
                settingsStore.update((d) => (d.floating.scrollToTop.verticalPercent = v), 100);
              }}
              class="min-w-0 flex-1"
            />
            <span class="w-8 shrink-0 text-right tabular-nums" style="color: var(--text-muted);">
              {settingsStore.value.floating.scrollToTop.verticalPercent}%
            </span>
          </div>
        </div>

        <div class="flex shrink-0 items-center justify-between">
          <span class="font-medium">{t.floatingAutoDimLabel}</span>
          <SquishSwitch
            size="sm"
            checked={settingsStore.value.floating.autoDimInReader}
            ariaLabel={t.floatingAutoDimLabel}
            onchange={(checked) => {
              settingsStore.update((d) => (d.floating.autoDimInReader = checked));
            }}
          />
        </div>
      {/if}

      <button
        type="button"
        onclick={() => openFullSettings("floating")}
        class="gpu-press inline-flex shrink-0 items-center justify-center gap-1.5 rounded-xl border px-3 py-2 font-medium hover:opacity-85"
        style="border-color: var(--border); background-color: var(--surface-subtle); color: var(--accent);"
      >
        <ExternalLink size={12} />
        <span>{t.openFullSettingsBtn}</span>
      </button>
    </div>
  {/if}

  <!-- Reading Viewport Container -->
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
    ontouchstart={wakeFloatingControls}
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
      <div
        class="flex h-full w-full flex-col items-center justify-center gap-3 text-sm"
        style="color: var(--text-muted);"
      >
        <LatticeLoader size="lg" label={t.loadingPages} showTimer />
      </div>
    {:else if lockedChapterInfo}
      <div
        in:backdropFade|local={{ duration: 150 }}
        class="flex h-full w-full items-center justify-center overflow-y-auto px-4 pt-16 pb-8"
        style="padding-top: calc(4.25rem + var(--safe-top)); padding-bottom: calc(2rem + var(--safe-bottom));"
      >
        <ChapterLockState
          accessState={lockedChapterInfo.accessState}
          chapterName={lockedChapterInfo.chapterName}
          chapterUrl={lockedChapterInfo.chapterUrl}
          waitFreeAt={lockedChapterInfo.waitFreeAt}
          lockReason={lockedChapterInfo.lockReason}
          prevFreeUrl={lockedChapterInfo.prevFreeUrl}
          nextFreeUrl={lockedChapterInfo.nextFreeUrl}
          prevFreeLabel={lockedChapterInfo.prevFreeLabel}
          nextFreeLabel={lockedChapterInfo.nextFreeLabel}
          compact={isCompactMobile}
          onNavigateChapter={(targetUrl) => jumpToChapter(targetUrl)}
          onOpenExternal={(targetUrl) => void handleOpenExternalUrl(targetUrl)}
          onBack={() => void exitReader()}
          onRetry={() => void loadInitial(chapterUrl, 0, 0, 0, true)}
        />
      </div>
    {:else if errorState}
      <div
        in:backdropFade|local={{ duration: 150 }}
        class="flex h-full w-full flex-col items-center justify-center gap-4 overflow-y-auto px-4 py-6"
        style="padding-top: calc(4.5rem + var(--safe-top)); padding-bottom: calc(2rem + var(--safe-bottom)); padding-left: max(1rem, var(--safe-left)); padding-right: max(1rem, var(--safe-right));"
      >
        <div class="w-full max-w-xl">
          <SourceDiagnosticCard
            error={errorState}
            fallbackUrl={chapterUrl}
            verifying={verifyingBlocked}
            {loggingIn}
            onRetry={() => void loadInitial(chapterUrl, initialScrollRatio, initialPageIndex, 0, true)}
            onVerify={(u) => void handleManualVerify(u)}
            onLogin={(u) => void handleBrowserLogin(u)}
            onOpenExternal={(u) => void handleOpenExternalUrl(u)}
            onOpenNetworkSettings={() => router.goSettings("network")}
          />
        </div>
        <button
          type="button"
          onclick={exitReader}
          class="gpu-press rounded-xl border px-4 py-2 text-xs font-medium"
          style="border-color: var(--border); background-color: var(--surface);"
        >
          {t.back}
        </button>
      </div>
    {:else}
      <!-- VERTICAL READING MODE (Continuous Vertical Scroll + Chapter Dividers) -->
      {#key verticalChapterTransitionKey}
        <div
          bind:this={verticalContentEl}
          in:backdropFade|local={{ duration: 175 }}
          class="mx-auto flex w-full max-w-[900px] flex-col items-center pt-14"
          style="padding-left: max({effectiveVerticalMarginPx}px, var(--safe-left)); padding-right: max({effectiveVerticalMarginPx}px, var(--safe-right)); padding-bottom: calc(7rem + {verticalZoomExtraBottomPx}px); {verticalZoomStyle}"
        >
          {#each strip as chap, chapIdx (chap.url)}
            {@const isActiveChap = normUrl(chap.url) === normUrl(activeUrl)}
            <section data-chapter-url={chap.url} class="flex w-full flex-col">
              {#if chapIdx > 0}
                <!-- Continuous Chapter Divider -->
                <div
                  class="my-7 flex flex-col items-center gap-1.5 rounded-xl border px-4 py-3 text-center"
                  style="background-color: var(--surface); border-color: var(--border);"
                >
                  <div class="text-[11px]" style="color: var(--text-muted);">
                    {t.chapterDividerFinished(strip[chapIdx - 1]?.name ?? "")}
                  </div>
                  <div class="flex w-full items-center gap-3 text-xs font-semibold">
                    <div class="h-px flex-1" style="background-color: var(--border);"></div>
                    <span style="color: var(--accent);">{chap.name}</span>
                    <div class="h-px flex-1" style="background-color: var(--border);"></div>
                  </div>
                </div>
              {/if}

              {#if isChapterAccessLocked(chap)}
                <div class="my-4 w-full">
                  <ChapterLockState
                    accessState={chap.accessState}
                    chapterName={chap.name}
                    chapterUrl={chap.url}
                    waitFreeAt={chap.waitFreeAt}
                    lockReason={chap.lockReason}
                    prevFreeUrl={chap.prevFree}
                    nextFreeUrl={chap.nextFree}
                    compact
                    onNavigateChapter={(targetUrl) => jumpToChapter(targetUrl)}
                    onOpenExternal={(targetUrl) => void handleOpenExternalUrl(targetUrl)}
                    onBack={() => void exitReader()}
                  />
                </div>
              {:else}
                <div class="flex w-full flex-col" style="gap: {effectiveVerticalGapPx}px;">
                  {#each chap.images as token, imgIdx (`${chap.url}:${imgIdx}`)}
                    {@const pKey = `${chap.url}:${imgIdx}`}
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
              <div
                in:viewReveal|local={{ duration: 150, y: 4 }}
                class="flex items-center gap-2 text-xs"
                style="color: var(--text-muted);"
              >
                <LatticeLoader size="sm" label={t.loadingNextChapter} inline />
              </div>
            {:else if lastChapter?.next}
              <div in:viewReveal|local={{ duration: 150, y: 4 }}>
                <button
                  type="button"
                  onclick={() => {
                    if (lastChapter?.next) {
                      jumpToChapter(lastChapter.next);
                    }
                  }}
                  class="gpu-press inline-flex min-h-[44px] items-center gap-2 rounded-2xl px-6 py-3 text-sm font-semibold shadow-sm hover:opacity-90"
                  style="background-color: var(--accent); color: var(--accent-fg);"
                >
                  <span>{t.nextChapter}</span>
                  <ChevronRight size={17} />
                </button>
              </div>
            {:else}
              <div
                in:viewReveal|local={{ duration: 150, y: 4 }}
                class="rounded-xl border px-5 py-3 text-xs font-medium"
                style="background-color: var(--surface); border-color: var(--border); color: var(--text-muted);"
              >
                {t.reachedLatest}
              </div>
            {/if}
          </div>
        </div>
      {/key}
    {/if}
  </div>

  <!-- Reader Page Image Action Sheet (Touch Long-Press) / Context Menu (Desktop Right-Click) -->
  {#if imageMenuTarget}
    {@const menu = imageMenuTarget}
    {@const useBottomSheet = isCompactMobile || !menu.isContextMenu}
    {@const minL = Math.max(12, deviceEnv.info.insets.cutoutLeft + 8)}
    {@const maxL = Math.max(minL, deviceEnv.viewportWidth - Math.max(12, deviceEnv.info.insets.cutoutRight + 8) - 256)}
    {@const clampedLeft = Math.max(minL, Math.min(maxL, menu.clientX))}
    {@const minT = Math.max(12, deviceEnv.info.insets.cutoutTop + 8)}
    {@const maxT = Math.max(minT, deviceEnv.viewportHeight - Math.max(12, deviceEnv.info.insets.cutoutBottom + 8) - 156)}
    {@const clampedTop = Math.max(minT, Math.min(maxT, menu.clientY))}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local={{ duration: useBottomSheet ? 200 : 140 }}
      onclick={() => {
        if (!imageActionBusy) imageMenuTarget = null;
      }}
      oncontextmenu={(e) => {
        e.preventDefault();
        if (!imageActionBusy) imageMenuTarget = null;
      }}
      class="fixed inset-0 z-50 {useBottomSheet ? 'modal-backdrop' : 'bg-transparent'}"
    ></div>

    {#if useBottomSheet}
      <div
        transition:drawerSlide|local={{ side: "bottom", distance: 48, duration: 200 }}
        role="menu"
        tabindex="-1"
        onpointerdown={(e) => e.stopPropagation()}
        class="glass-chrome fixed right-0 bottom-0 left-0 z-50 flex w-full flex-col gap-2.5 rounded-t-3xl border-t px-4 pt-1 pb-4"
        style="padding-bottom: max(1.1rem, var(--safe-bottom)); padding-left: max(1rem, var(--safe-left)); padding-right: max(1rem, var(--safe-right)); border-color: var(--border); box-shadow: var(--shadow-lg);"
      >
        <div class="sheet-handle" aria-hidden="true"></div>
        <div class="flex items-center justify-between gap-2 pb-0.5">
          <span class="text-sm font-bold">{t.readerImgActionTitle(menu.pageIndex + 1)}</span>
          <button
            type="button"
            disabled={imageActionBusy !== null}
            onclick={() => (imageMenuTarget = null)}
            class="gpu-press flex h-8 w-8 items-center justify-center rounded-xl opacity-75 hover:opacity-100"
            aria-label={t.cancel}
          >
            <X size={16} />
          </button>
        </div>

        <button
          type="button"
          role="menuitem"
          disabled={imageActionBusy !== null}
          onclick={() => void handleDownloadImageAction()}
          class="gpu-press flex min-h-[52px] w-full items-center gap-3 rounded-2xl border px-3.5 py-2.5 text-left disabled:opacity-55"
          style="border-color: var(--border); background-color: var(--surface-subtle);"
        >
          <span
            class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl"
            style="background-color: var(--accent-soft); color: var(--accent);"
          >
            {#if imageActionBusy === "download"}
              <Loader2 size={17} class="animate-spin" />
            {:else}
              <Download size={17} />
            {/if}
          </span>
          <div class="min-w-0">
            <div class="text-sm font-semibold">{t.readerImgDownloadBtn}</div>
            <div class="truncate text-[11px]" style="color: var(--text-muted);">
              {t.readerImgDownloadDesc}
            </div>
          </div>
        </button>

        <button
          type="button"
          role="menuitem"
          disabled={imageActionBusy !== null}
          onclick={() => void handleSetCoverAction()}
          class="gpu-press flex min-h-[52px] w-full items-center gap-3 rounded-2xl border px-3.5 py-2.5 text-left disabled:opacity-55"
          style="border-color: var(--border); background-color: var(--surface-subtle);"
        >
          <span
            class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl"
            style="background-color: var(--accent-soft); color: var(--accent);"
          >
            {#if imageActionBusy === "cover"}
              <Loader2 size={17} class="animate-spin" />
            {:else}
              <ImageIcon size={17} />
            {/if}
          </span>
          <div class="min-w-0">
            <div class="text-sm font-semibold">{t.readerImgSetCoverBtn}</div>
            <div class="truncate text-[11px]" style="color: var(--text-muted);">
              {t.readerImgSetCoverDesc}
            </div>
          </div>
        </button>
      </div>
    {:else}
      <div
        transition:popoverPop|local={{ duration: 140, y: -4 }}
        role="menu"
        tabindex="-1"
        onpointerdown={(e) => e.stopPropagation()}
        oncontextmenu={(e) => e.preventDefault()}
        class="glass-chrome fixed z-50 flex w-64 flex-col gap-1 rounded-2xl border p-1.5 shadow-xl"
        style="left: {clampedLeft}px; top: {clampedTop}px; border-color: var(--border); box-shadow: var(--shadow-lg);"
      >
        <div
          class="px-2.5 py-1 text-[11px] font-semibold"
          style="color: var(--text-muted);"
        >
          {t.readerImgActionTitle(menu.pageIndex + 1)}
        </div>
        <button
          type="button"
          role="menuitem"
          disabled={imageActionBusy !== null}
          onclick={() => void handleDownloadImageAction()}
          class="gpu-press flex min-h-[38px] w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-xs font-semibold hover:opacity-90 disabled:opacity-55"
          style="background-color: var(--surface-subtle); color: var(--text);"
        >
          {#if imageActionBusy === "download"}
            <Loader2 size={14} class="shrink-0 animate-spin" style="color: var(--accent);" />
          {:else}
            <Download size={14} class="shrink-0" style="color: var(--accent);" />
          {/if}
          <span>{t.readerImgDownloadBtn}</span>
        </button>
        <button
          type="button"
          role="menuitem"
          disabled={imageActionBusy !== null}
          onclick={() => void handleSetCoverAction()}
          class="gpu-press flex min-h-[38px] w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-xs font-semibold hover:opacity-90 disabled:opacity-55"
          style="background-color: var(--surface-subtle); color: var(--text);"
        >
          {#if imageActionBusy === "cover"}
            <Loader2 size={14} class="shrink-0 animate-spin" style="color: var(--accent);" />
          {:else}
            <ImageIcon size={14} class="shrink-0" style="color: var(--accent);" />
          {/if}
          <span>{t.readerImgSetCoverBtn}</span>
        </button>
      </div>
    {/if}
  {/if}

  <!-- Bottom Reading Progress Bar with Seek Support & One-Handed Thumb Clustering -->
  {#if !loadingInitial && !errorState && activeChapter && totalPages > 0}
    <footer
      data-hud-hidden={!toolbarVisible ? "true" : undefined}
      class="reader-bottom-bar reader-chrome-transition glass-chrome fixed right-0 bottom-0 left-0 z-30 flex items-center gap-2 border-t px-3 py-2.5 sm:gap-3 sm:px-5"
      style="padding-bottom: calc(0.625rem + var(--safe-bottom)); padding-left: max(0.75rem, var(--safe-left)); padding-right: max(0.75rem, var(--safe-right)); border-color: var(--border); opacity: {toolbarVisible
        ? 1
        : 0}; visibility: {toolbarVisible ? 'visible' : 'hidden'}; pointer-events: {toolbarVisible
        ? 'auto'
        : 'none'}; transform: translate3d(0, {toolbarVisible ? '0px' : '10px'}, 0);"
    >
      {#if oneHandedMode === "left"}
        <div class="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            disabled={!activeChapter.prev}
            onclick={() => activeChapter?.prev && jumpToChapter(activeChapter.prev)}
            class="btn-3d btn-3d-surface gpu-press touch-target flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl border disabled:opacity-35"
            style="border-color: var(--border); background-color: var(--surface);"
            title={t.prevChapterTooltip}
            aria-label={t.prevChapterTooltip}
          >
            <ChevronLeft size={16} />
          </button>
          <button
            type="button"
            disabled={!activeChapter.next}
            onclick={() => activeChapter?.next && jumpToChapter(activeChapter.next)}
            class="btn-3d btn-3d-surface gpu-press touch-target flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl border disabled:opacity-35"
            style="border-color: var(--border); background-color: var(--surface);"
            title={t.nextChapterTooltip}
            aria-label={t.nextChapterTooltip}
          >
            <ChevronRight size={16} />
          </button>
        </div>
      {:else if oneHandedMode === "default"}
        <button
          type="button"
          disabled={!activeChapter.prev}
          onclick={() => activeChapter?.prev && jumpToChapter(activeChapter.prev)}
          class="btn-3d btn-3d-surface gpu-press touch-target flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl border disabled:opacity-35"
          style="border-color: var(--border); background-color: var(--surface);"
          title={t.prevChapterTooltip}
          aria-label={t.prevChapterTooltip}
        >
          <ChevronLeft size={16} />
        </button>
      {/if}

      <div class="flex min-w-0 flex-1 items-center gap-3">
        <span class="shrink-0 text-xs font-semibold tabular-nums" style="color: var(--accent);">
          {focusedPageIdx + 1} / {totalPages}
        </span>
        <input
          type="range"
          min="1"
          max={totalPages}
          step="1"
          value={Math.min(totalPages, focusedPageIdx + 1)}
          onpointerdown={() => {
            scrubbing = true;
          }}
          onpointerup={() => {
            scrubbing = false;
            scheduleToolbarAutoHide();
          }}
          onpointercancel={() => {
            scrubbing = false;
            scheduleToolbarAutoHide();
          }}
          oninput={(e) => {
            seekToPage(Number(e.currentTarget.value) - 1);
          }}
          onchange={() => {
            scrubbing = false;
            scheduleToolbarAutoHide();
          }}
          class="h-1.5 w-full cursor-pointer"
          aria-label={t.readerProgressSeek}
        />
        <span class="hidden shrink-0 text-[11px] tabular-nums sm:inline" style="color: var(--text-muted);">
          {Math.round(((focusedPageIdx + 1) / Math.max(1, totalPages)) * 100)}%
        </span>
      </div>

      {#if oneHandedMode === "right"}
        <div class="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            disabled={!activeChapter.prev}
            onclick={() => activeChapter?.prev && jumpToChapter(activeChapter.prev)}
            class="btn-3d btn-3d-surface gpu-press touch-target flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl border disabled:opacity-35"
            style="border-color: var(--border); background-color: var(--surface);"
            title={t.prevChapterTooltip}
            aria-label={t.prevChapterTooltip}
          >
            <ChevronLeft size={16} />
          </button>
          <button
            type="button"
            disabled={!activeChapter.next}
            onclick={() => activeChapter?.next && jumpToChapter(activeChapter.next)}
            class="btn-3d btn-3d-surface gpu-press touch-target flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl border disabled:opacity-35"
            style="border-color: var(--border); background-color: var(--surface);"
            title={t.nextChapterTooltip}
            aria-label={t.nextChapterTooltip}
          >
            <ChevronRight size={16} />
          </button>
        </div>
      {:else if oneHandedMode === "default"}
        <button
          type="button"
          disabled={!activeChapter.next}
          onclick={() => activeChapter?.next && jumpToChapter(activeChapter.next)}
          class="btn-3d btn-3d-surface gpu-press touch-target flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl border disabled:opacity-35"
          style="border-color: var(--border); background-color: var(--surface);"
          title={t.nextChapterTooltip}
          aria-label={t.nextChapterTooltip}
        >
          <ChevronRight size={16} />
        </button>
      {/if}
    </footer>
  {/if}

  <FloatingControls
    screen="reader"
    inReader={true}
    showScrollTop={showScrollTopBtn}
    onScrollTop={() => scrollToStartOfContainer(true)}
    onLongPressScrollTop={() => {
      quickFloatConfig = "scrollToTop";
      quickSettingsOpen = false;
      openQuickCat = null;
      chapterJumpOpen = false;
      wakeFloatingControls();
    }}
    onToggleReaderSettings={toggleQuickSettings}
    onLongPressReaderSettings={() => openFullSettings("reader")}
    readerSettingsActive={quickSettingsOpen || quickFloatConfig !== null}
    onCycleOrientationLock={cycleOrientationLock}
    onLongPressOrientationLock={() => {
      quickFloatConfig = "orientationLock";
      quickSettingsOpen = false;
      openQuickCat = null;
      chapterJumpOpen = false;
      wakeFloatingControls();
    }}
    orientationLock={readerSettings.orientationLock}
    dimmed={controlsDimmed}
    fadedOut={!toolbarVisible &&
      !quickSettingsOpen &&
      quickFloatConfig === null &&
      !chapterJumpOpen}
  />
</div>

<style>
  @media (max-height: 520px) {
    .reader-quick-popover {
      top: calc(0.65rem + var(--safe-top)) !important;
      max-height: calc(100dvh - 1.3rem - var(--safe-top) - var(--safe-bottom)) !important;
      padding: 0.65rem;
      gap: 0.45rem;
    }
  }
</style>
