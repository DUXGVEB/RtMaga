<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { api, formatAppError } from "./lib/api";
  import { downloadsStore } from "./lib/stores/downloads.svelte";
  import AppBackgroundLayer from "./lib/components/AppBackgroundLayer.svelte";
  import AppHeader from "./lib/components/AppHeader.svelte";
  import AppIntroSplash from "./lib/components/AppIntroSplash.svelte";
  import CanvasProgressOverlay from "./lib/components/CanvasProgressOverlay.svelte";
  import FetchFailureModal from "./lib/components/FetchFailureModal.svelte";
  import GlassDialog from "./lib/components/GlassDialog.svelte";
  import HeroTransitionLayer from "./lib/components/HeroTransitionLayer.svelte";
  import NavFab from "./lib/components/NavFab.svelte";
  import NotificationDrawer from "./lib/components/NotificationDrawer.svelte";
  import RandomMangaModal from "./lib/components/RandomMangaModal.svelte";
  import ToastContainer from "./lib/components/ToastContainer.svelte";
  import UpdatePromptModal from "./lib/components/UpdatePromptModal.svelte";
  import {
    animatePageSlide,
    PAGE_FLIP_DURATION_MS,
    prefersReducedMotion,
    pressable,
    readElementTranslateX,
  } from "./lib/motion";
  import { appReleaseStore } from "./lib/stores/appRelease.svelte";
  import { deviceEnv } from "./lib/stores/deviceEnv.svelte";
  import { extractionJobsStore } from "./lib/stores/extractionJobs.svelte";
  import { fetchFailureStore } from "./lib/stores/fetchFailure.svelte";
  import { libraryCache } from "./lib/stores/libraryCache.svelte";
  import { notificationsStore } from "./lib/stores/notifications.svelte";
  import { randomMangaStore } from "./lib/stores/randomManga.svelte";
  import { readingNotificationStore } from "./lib/stores/readingNotification.svelte";
  import {
    hasSettingsSubScreenRoute,
    isPreloadedRoute,
    PRELOADED_ROUTES,
    router,
    type NavTransitionDirection,
    type PreloadedRouteName,
    type Route,
  } from "./lib/stores/router.svelte";
  import { settingsStore } from "./lib/stores/settings.svelte";
  import { toasts } from "./lib/stores/toast.svelte";
  import { updatesStore } from "./lib/stores/updates.svelte";
  import { installGlobalTouchClickGuard } from "./lib/touchGuard";
  import type { CrashRecoverySession } from "./lib/types";
  import { classifyUrlInput } from "./lib/urlInput";
  import Bookmarks from "./pages/Bookmarks.svelte";
  import Browse from "./pages/Browse.svelte";
  import History from "./pages/History.svelte";
  import Home from "./pages/Home.svelte";
  import Manga from "./pages/Manga.svelte";
  import Reader from "./pages/Reader.svelte";
  import Search from "./pages/Search.svelte";
  import Settings from "./pages/Settings.svelte";
  import Sources from "./pages/Sources.svelte";

  type FullscreenRoute = Extract<Route, { name: "browse" | "reader" }>;
  type ChromeDynamicRoute = Extract<Route, { name: "manga" }>;

  interface ChromeDynamicEntry {
    uid: number;
    key: string;
    route: ChromeDynamicRoute;
  }

  interface FullscreenDynamicEntry {
    uid: number;
    key: string;
    route: FullscreenRoute;
  }

  function isFullscreenRoute(route: Route): route is FullscreenRoute {
    return route.name === "browse" || route.name === "reader";
  }

  function isChromeDynamicRoute(route: Route): route is ChromeDynamicRoute {
    return route.name === "manga";
  }

  function routeSlotKey(route: Route): string {
    if (route.name === "manga") return `manga:${route.id}`;
    if (route.name === "browse") return `browse:${route.sourceId ?? ""}:${route.url}`;
    if (route.name === "reader") return `reader:${route.mangaId}`;
    return route.name;
  }

  function isFullscreenSurface(route: Route, settingsSubActive: boolean): boolean {
    return (
      isFullscreenRoute(route) ||
      (route.name === "settings" && (settingsSubActive || hasSettingsSubScreenRoute(route)))
    );
  }

  let chromeLayerEl = $state<HTMLDivElement | null>(null);
  let introActive = $state(true);
  let preloadReady = $state(false);
  let crashRecovery = $state<CrashRecoverySession | null>(null);
  const t = $derived(settingsStore.t);
  let chromeDynamicEntries = $state<ChromeDynamicEntry[]>([]);
  let fullscreenEntries = $state<FullscreenDynamicEntry[]>([]);
  let activeChromePaneId = $state<string>("home");
  let exitingChromePaneId = $state<string | null>(null);
  let activeFullscreenUid = $state<number | null>(null);
  let exitingFullscreenUid = $state<number | null>(null);
  let chromeLayerHidden = $state(false);
  let transitioning = $state(false);

  const preloadedPaneEls: Partial<Record<PreloadedRouteName, HTMLElement>> = {};
  const dynamicPaneEls = new Map<number, HTMLElement>();
  let nextPaneUid = 1;
  let activeAnimations: Animation[] = [];
  let transitionToken = 0;
  let lastHandledSeq = 0;
  let lastAppliedSettingsSub = false;
  let prevRouteSnapshot: Route = { name: "home" };
  let preloadRaf: number | null = null;
  let preloadTimer: number | null = null;
  let deferredStarted = false;

  function startDeferredServices() {
    if (deferredStarted) return;
    deferredStarted = true;
    void downloadsStore.init();
    void updatesStore.init();
    void notificationsStore.init();
    void extractionJobsStore.init();
    void appReleaseStore.init();
  }

  function handleIntroComplete() {
    introActive = false;
    startDeferredServices();
    if (preloadReady) return;
    const enablePreload = () => {
      preloadRaf = null;
      preloadTimer = window.setTimeout(() => {
        preloadTimer = null;
        preloadReady = true;
      }, 60);
    };
    if (typeof requestAnimationFrame === "function") {
      preloadRaf = requestAnimationFrame(enablePreload);
    } else {
      preloadReady = true;
    }
  }

  function bindPreloadedPane(node: HTMLElement, name: PreloadedRouteName) {
    preloadedPaneEls[name] = node;
    return {
      destroy() {
        if (preloadedPaneEls[name] === node) {
          delete preloadedPaneEls[name];
        }
      },
    };
  }

  function bindDynamicPane(node: HTMLElement, uid: number) {
    dynamicPaneEls.set(uid, node);
    return {
      destroy() {
        if (dynamicPaneEls.get(uid) === node) {
          dynamicPaneEls.delete(uid);
        }
      },
    };
  }

  function resolveChromePaneEl(paneId: string | null): HTMLElement | null {
    if (!paneId) return null;
    if (paneId.startsWith("dyn:")) {
      const uid = Number(paneId.slice(4));
      return dynamicPaneEls.get(uid) ?? null;
    }
    return preloadedPaneEls[paneId as PreloadedRouteName] ?? null;
  }

  function clearPaneAnimStyles(el: HTMLElement | null) {
    if (!el) return;
    el.style.transform = "";
    el.style.willChange = "";
    el.style.visibility = "";
    el.style.pointerEvents = "";
    el.style.zIndex = "";
    el.classList.remove("route-pane-edge-shadow", "route-pane-enter-right", "route-pane-enter-left");
  }

  function cancelActiveSlides() {
    transitionToken += 1;
    for (const anim of activeAnimations) {
      try {
        anim.cancel();
      } catch {
      }
    }
    activeAnimations = [];
    clearPaneAnimStyles(chromeLayerEl);
    for (const name of PRELOADED_ROUTES) {
      clearPaneAnimStyles(preloadedPaneEls[name] ?? null);
    }
    for (const el of dynamicPaneEls.values()) {
      clearPaneAnimStyles(el);
    }
  }

  function getActiveScrollPane(): HTMLElement | null {
    if (router.current.name === "reader") return null;
    if (router.current.name === "browse" && activeFullscreenUid !== null) {
      return dynamicPaneEls.get(activeFullscreenUid) ?? null;
    }
    if (router.current.name === "settings" && router.settingsSubScreenActive) {
      return document.querySelector<HTMLElement>('[data-settings-subscreen-scroll="true"]');
    }
    return resolveChromePaneEl(activeChromePaneId);
  }

  function resumeCrashRecovery() {
    const session = crashRecovery;
    if (!session) return;
    crashRecovery = null;
    router.goReader(session.mangaId, session.chapterUrl, session.scrollRatio, session.pageIndex);
  }

  function dismissCrashRecovery() {
    if (!crashRecovery) return;
    crashRecovery = null;
    void api.clearReaderSession().catch(() => {});
  }

  let resolveBootReady: (() => void) | null = null;
  const bootReadyPromise = new Promise<void>((resolve) => {
    resolveBootReady = resolve;
  });

  onMount(() => {
    let alive = true;
    const stopFetchFailure = fetchFailureStore.init();
    router.installBackBridge();
    const stopTouchGuard = installGlobalTouchClickGuard();
    const coreInit = Promise.allSettled([deviceEnv.init(), settingsStore.init()]);
    void coreInit.finally(() => {
      resolveBootReady?.();
      resolveBootReady = null;
      const pendingUrl = (
        window as unknown as { __rtmagaPendingIncomingUrl?: string | null }
      ).__rtmagaPendingIncomingUrl;
      if (alive && !pendingUrl && router.current.name === "home") {
        void api
          .getCrashRecoverySession()
          .then((session) => {
            if (alive && session && router.current.name === "home") {
              crashRecovery = session;
            }
          })
          .catch(() => {});
      }
    });

    const stopReadingNotifDeepLinks = readingNotificationStore.init((action) => {
      const current = router.current;
      const alreadyViewingSameChapter =
        current.name === "reader" &&
        current.mangaId === action.mangaId &&
        current.chapterUrl.replace(/\/$/, "") === action.chapterUrl.replace(/\/$/, "");
      if (alreadyViewingSameChapter && action.actionKind !== "next_chapter") {
        return;
      }
      router.goReader(
        action.mangaId,
        action.chapterUrl,
        action.scrollRatio,
        action.pageIndex
      );
    });

    let lastLogAt = 0;
    const forwardClientError = (category: string, message: string, detail?: string) => {
      const now = Date.now();
      if (now - lastLogAt < 1500) return;
      lastLogAt = now;
      void api
        .logClientError({
          level: "error",
          category,
          message: message.slice(0, 500),
          detail: detail ? detail.slice(0, 2000) : null,
        })
        .catch(() => {});
    };

    const onWindowError = (event: ErrorEvent) => {
      const msg = event.message || "Unhandled frontend error";
      const stack =
        event.error && typeof event.error === "object" && "stack" in event.error
          ? String((event.error as { stack?: unknown }).stack ?? "")
          : `${event.filename || ""}:${event.lineno || 0}:${event.colno || 0}`;
      forwardClientError("ui_error", msg, stack);
    };

    const onUnhandledRejection = (event: PromiseRejectionEvent) => {
      const reason = event.reason;
      const msg =
        reason instanceof Error
          ? reason.message
          : typeof reason === "string"
            ? reason
            : "Unhandled promise rejection";
      const detail = reason instanceof Error ? reason.stack : undefined;
      forwardClientError("ui_rejection", msg, detail);
    };

    let incomingUrlSeq = 0;
    const handleIncomingUrl = async (raw: string) => {
      const classified = classifyUrlInput(raw);
      if (classified.kind !== "direct_link") {
        if (classified.kind === "keyword" && classified.query) {
          router.goSources(classified.query);
        }
        return;
      }
      const seq = ++incomingUrlSeq;
      await bootReadyPromise;
      if (seq !== incomingUrlSeq) return;
      const openedWebView = await fetchFailureStore.maybeOpenInWebViewMode(classified.url, {
        onTryNormalMode: (finalUrl) => {
          void handleIncomingUrl(finalUrl);
        },
      });
      if (openedWebView || seq !== incomingUrlSeq) return;
      try {
        const res = await api.importMangaFromUrl(classified.url);
        if (seq !== incomingUrlSeq) return;
        libraryCache.setMangaDetail(res.manga);
        libraryCache.invalidateSources();
        router.goManga(res.manga.id);
      } catch (err) {
        if (seq !== incomingUrlSeq) return;
        const handled = fetchFailureStore.handleFetchError(
          err,
          classified.url,
          () => {
            void handleIncomingUrl(classified.url);
          },
          { explicitRetry: false }
        );
        if (!handled) {
          toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 4500);
        }
      }
    };

    const onIncomingUrlEvent = (event: Event) => {
      const detail = (event as CustomEvent<{ url?: string }>).detail;
      if (detail?.url) {
        (window as unknown as { __rtmagaPendingIncomingUrl?: string | null }).__rtmagaPendingIncomingUrl =
          null;
        void handleIncomingUrl(detail.url);
      }
    };
    window.addEventListener("rtmaga:incoming-url", onIncomingUrlEvent);
    const pendingIncoming = (
      window as unknown as { __rtmagaPendingIncomingUrl?: string | null }
    ).__rtmagaPendingIncomingUrl;
    if (pendingIncoming) {
      (window as unknown as { __rtmagaPendingIncomingUrl?: string | null }).__rtmagaPendingIncomingUrl =
        null;
      void handleIncomingUrl(pendingIncoming);
    }

    const syncVisibility = () => {
      document.documentElement.dataset.pageHidden = document.hidden ? "true" : "false";
    };
    syncVisibility();
    document.addEventListener("visibilitychange", syncVisibility);
    window.addEventListener("error", onWindowError);
    window.addEventListener("unhandledrejection", onUnhandledRejection);

    return () => {
      alive = false;
      if (preloadRaf !== null && typeof cancelAnimationFrame === "function") {
        cancelAnimationFrame(preloadRaf);
        preloadRaf = null;
      }
      if (preloadTimer !== null) {
        window.clearTimeout(preloadTimer);
        preloadTimer = null;
      }
      stopTouchGuard();
      stopFetchFailure();
      resolveBootReady?.();
      resolveBootReady = null;
      stopReadingNotifDeepLinks();
      window.removeEventListener("rtmaga:incoming-url", onIncomingUrlEvent);
      document.removeEventListener("visibilitychange", syncVisibility);
      window.removeEventListener("error", onWindowError);
      window.removeEventListener("unhandledrejection", onUnhandledRejection);
    };
  });

  onDestroy(() => {
    cancelActiveSlides();
  });

  const isReader = $derived(router.current.name === "reader");
  const isSettingsSubScreen = $derived(
    router.current.name === "settings" && router.settingsSubScreenActive
  );
  const showGlobalFab = $derived(
    !isReader &&
      !isSettingsSubScreen &&
      !notificationsStore.drawerOpen &&
      !randomMangaStore.isOpen
  );

  function runPairedSlide(
    outgoingEl: HTMLElement | null,
    incomingEl: HTMLElement | null,
    dir: NavTransitionDirection,
    startOutX: number,
    startInX: number | null,
    onDone: () => void
  ) {
    if (dir === "none" || prefersReducedMotion() || (!outgoingEl && !incomingEl)) {
      onDone();
      return;
    }

    const token = transitionToken;
    transitioning = true;

    const outTo = dir === "forward" ? "translate3d(-100%, 0, 0)" : "translate3d(100%, 0, 0)";
    const inFrom =
      startInX !== null
        ? `translate3d(${startInX.toFixed(1)}px, 0, 0)`
        : dir === "forward"
          ? "translate3d(100%, 0, 0)"
          : "translate3d(-100%, 0, 0)";
    const outFrom =
      Math.abs(startOutX) > 0.5
        ? `translate3d(${startOutX.toFixed(1)}px, 0, 0)`
        : "translate3d(0%, 0, 0)";

    const anims: Animation[] = [];

    if (outgoingEl) {
      outgoingEl.style.visibility = "visible";
      outgoingEl.style.pointerEvents = "none";
      outgoingEl.style.willChange = "transform";
      outgoingEl.style.zIndex = dir === "back" ? "3" : "2";
      if (dir === "back") {
        outgoingEl.classList.add("route-pane-edge-shadow");
      }
      const animOut = animatePageSlide(outgoingEl, outFrom, outTo, PAGE_FLIP_DURATION_MS);
      if (animOut) anims.push(animOut);
    }

    if (incomingEl) {
      incomingEl.classList.remove("route-pane-enter-right", "route-pane-enter-left");
      incomingEl.style.visibility = "visible";
      incomingEl.style.pointerEvents = "auto";
      incomingEl.style.willChange = "transform";
      incomingEl.style.zIndex = dir === "forward" ? "3" : "2";
      if (dir === "forward") {
        incomingEl.classList.add("route-pane-edge-shadow");
      }
      const animIn = animatePageSlide(
        incomingEl,
        inFrom,
        "translate3d(0%, 0, 0)",
        PAGE_FLIP_DURATION_MS
      );
      if (animIn) anims.push(animIn);
    }

    if (anims.length === 0) {
      onDone();
      return;
    }

    activeAnimations = anims;
    let settled = false;
    const finalize = () => {
      if (settled || token !== transitionToken) return;
      settled = true;
      onDone();
      void tick().then(() => {
        if (token !== transitionToken) return;
        for (const anim of anims) {
          try {
            anim.cancel();
          } catch {
          }
        }
        activeAnimations = [];
        clearPaneAnimStyles(outgoingEl);
        clearPaneAnimStyles(incomingEl);
      });
    };

    void Promise.allSettled(anims.map((a) => a.finished)).then(finalize);
  }

  function isElementVisibleForInterrupt(el: HTMLElement | null): boolean {
    if (!el || typeof window === "undefined") return false;
    return window.getComputedStyle(el).visibility === "visible";
  }

  function applyRouteTransition(prev: Route, next: Route, dir: NavTransitionDirection) {
    const prevSettingsSub = lastAppliedSettingsSub;
    const nextSettingsSub = next.name === "settings" && hasSettingsSubScreenRoute(next);
    const wasFullscreen = isFullscreenSurface(prev, prevSettingsSub);
    const nowFullscreen = isFullscreenSurface(next, nextSettingsSub);

    const prevChromeId = activeChromePaneId;
    const prevFullUid = activeFullscreenUid;

    let preOutEl: HTMLElement | null = null;
    if (wasFullscreen && !nowFullscreen) {
      preOutEl = prevFullUid !== null ? (dynamicPaneEls.get(prevFullUid) ?? null) : null;
    } else if (!wasFullscreen && nowFullscreen) {
      preOutEl = chromeLayerEl;
    } else if (!wasFullscreen && !nowFullscreen) {
      preOutEl = resolveChromePaneEl(prevChromeId);
    } else {
      preOutEl = prevFullUid !== null ? (dynamicPaneEls.get(prevFullUid) ?? null) : null;
    }

    let preInEl: HTMLElement | null = null;
    if (!nowFullscreen && isPreloadedRoute(next.name)) {
      preInEl = preloadedPaneEls[next.name] ?? null;
    } else if (wasFullscreen && !nowFullscreen) {
      preInEl = chromeLayerEl;
    }

    const wasMidFlight = transitioning;
    const startOutX = wasMidFlight && preOutEl ? readElementTranslateX(preOutEl) : 0;
    const startInX =
      wasMidFlight && preInEl && isElementVisibleForInterrupt(preInEl)
        ? readElementTranslateX(preInEl)
        : null;

    cancelActiveSlides();
    const token = transitionToken;
    transitioning = dir !== "none";
    lastAppliedSettingsSub = nextSettingsSub;

    if (next.name !== "settings") {
      router.settingsSubScreenActive = false;
    }

    if (exitingChromePaneId && exitingChromePaneId.startsWith("dyn:")) {
      const keepUid = activeChromePaneId.startsWith("dyn:")
        ? Number(activeChromePaneId.slice(4))
        : -1;
      chromeDynamicEntries = chromeDynamicEntries.filter((e) => e.uid === keepUid);
    }
    if (exitingFullscreenUid !== null) {
      fullscreenEntries = fullscreenEntries.filter((e) => e.uid === activeFullscreenUid);
    }
    exitingChromePaneId = null;
    exitingFullscreenUid = null;

    let nextChromeId = activeChromePaneId;
    let nextChromeDynUid: number | null = null;
    if (!nowFullscreen) {
      if (isPreloadedRoute(next.name)) {
        nextChromeId = next.name;
      } else if (isChromeDynamicRoute(next)) {
        const uid = nextPaneUid++;
        nextChromeDynUid = uid;
        chromeDynamicEntries = [
          ...chromeDynamicEntries,
          { uid, key: routeSlotKey(next), route: next },
        ];
        nextChromeId = `dyn:${uid}`;
      }
    } else if (next.name === "settings") {
      nextChromeId = "settings";
    }

    let nextFullUid: number | null = null;
    if (isFullscreenRoute(next)) {
      const existing =
        activeFullscreenUid !== null
          ? fullscreenEntries.find((e) => e.uid === activeFullscreenUid)
          : undefined;
      if (existing && existing.key === routeSlotKey(next) && dir === "none") {
        fullscreenEntries = fullscreenEntries.map((e) =>
          e.uid === existing.uid ? { ...e, route: next } : e
        );
        nextFullUid = existing.uid;
      } else {
        const uid = nextPaneUid++;
        nextFullUid = uid;
        fullscreenEntries = [
          ...fullscreenEntries,
          { uid, key: routeSlotKey(next), route: next },
        ];
      }
    }

    const cleanupOnSettle = () => {
      if (token !== transitionToken) return;
      chromeLayerHidden = nowFullscreen;
      exitingChromePaneId = null;
      exitingFullscreenUid = null;
      if (nextChromeId.startsWith("dyn:")) {
        const keepUid = Number(nextChromeId.slice(4));
        chromeDynamicEntries = chromeDynamicEntries.filter((e) => e.uid === keepUid);
      } else {
        chromeDynamicEntries = [];
      }
      if (nextFullUid !== null) {
        fullscreenEntries = fullscreenEntries.filter((e) => e.uid === nextFullUid);
      } else {
        fullscreenEntries = [];
      }
      transitioning = false;
    };

    if (!wasFullscreen && !nowFullscreen) {
      chromeLayerHidden = false;
      activeChromePaneId = nextChromeId;
      exitingChromePaneId = dir !== "none" && prevChromeId !== nextChromeId ? prevChromeId : null;
      activeFullscreenUid = null;

      const startInnerSlide = () => {
        if (token !== transitionToken) return;
        const outgoingEl = exitingChromePaneId ? resolveChromePaneEl(exitingChromePaneId) : null;
        const incomingEl = resolveChromePaneEl(nextChromeId);
        if (dir === "forward" && incomingEl) {
          incomingEl.scrollTop = 0;
        }
        runPairedSlide(outgoingEl, incomingEl, dir, startOutX, startInX, cleanupOnSettle);
      };

      if (nextChromeDynUid !== null || !resolveChromePaneEl(nextChromeId)) {
        void tick().then(startInnerSlide);
      } else {
        startInnerSlide();
      }
      return;
    }

    if (!wasFullscreen && nowFullscreen) {
      chromeLayerHidden = false;
      activeFullscreenUid = nextFullUid;
      if (next.name === "settings") {
        activeChromePaneId = "settings";
      }

      const startExitChromeSlide = () => {
        if (token !== transitionToken) return;
        const incomingEl =
          nextFullUid !== null ? (dynamicPaneEls.get(nextFullUid) ?? null) : null;
        runPairedSlide(chromeLayerEl, incomingEl, dir, startOutX, null, cleanupOnSettle);
      };

      if (nextFullUid !== null) {
        void tick().then(startExitChromeSlide);
      } else {
        startExitChromeSlide();
      }
      return;
    }

    if (wasFullscreen && !nowFullscreen) {
      chromeLayerHidden = false;
      activeChromePaneId = nextChromeId;
      activeFullscreenUid = null;
      exitingFullscreenUid = dir !== "none" ? prevFullUid : null;

      const startEnterChromeSlide = () => {
        if (token !== transitionToken) return;
        const innerTarget = resolveChromePaneEl(nextChromeId);
        if (dir === "forward" && innerTarget) {
          innerTarget.scrollTop = 0;
        }
        const outgoingEl =
          exitingFullscreenUid !== null ? (dynamicPaneEls.get(exitingFullscreenUid) ?? null) : null;
        runPairedSlide(outgoingEl, chromeLayerEl, dir, startOutX, startInX, cleanupOnSettle);
      };

      if (nextChromeDynUid !== null || !resolveChromePaneEl(nextChromeId)) {
        void tick().then(startEnterChromeSlide);
      } else {
        startEnterChromeSlide();
      }
      return;
    }

    chromeLayerHidden = true;
    activeFullscreenUid = nextFullUid;
    exitingFullscreenUid = dir !== "none" && prevFullUid !== nextFullUid ? prevFullUid : null;
    if (next.name === "settings") {
      activeChromePaneId = "settings";
    }

    const startFullscreenSlide = () => {
      if (token !== transitionToken) return;
      const outgoingEl =
        exitingFullscreenUid !== null ? (dynamicPaneEls.get(exitingFullscreenUid) ?? null) : null;
      const incomingEl =
        nextFullUid !== null ? (dynamicPaneEls.get(nextFullUid) ?? null) : null;
      runPairedSlide(outgoingEl, incomingEl, dir, startOutX, null, cleanupOnSettle);
    };

    if (nextFullUid !== null) {
      void tick().then(startFullscreenSlide);
    } else {
      startFullscreenSlide();
    }
  }

  $effect(() => {
    const seq = router.transitionSeq;
    const next = router.current;
    const dir = router.transitionDir;

    untrack(() => {
      if (seq === lastHandledSeq) {
        if (isFullscreenRoute(next) && activeFullscreenUid !== null) {
          const curEntry = fullscreenEntries.find((e) => e.uid === activeFullscreenUid);
          if (curEntry && curEntry.key === routeSlotKey(next)) {
            fullscreenEntries = fullscreenEntries.map((e) =>
              e.uid === activeFullscreenUid ? { ...e, route: next } : e
            );
          }
        } else if (next.name === "settings" && !hasSettingsSubScreenRoute(next)) {
          prevRouteSnapshot = next;
        }
        return;
      }
      lastHandledSeq = seq;
      const prev = prevRouteSnapshot;
      prevRouteSnapshot = next;
      applyRouteTransition(prev, next, dir);
    });
  });

  $effect(() => {
    const onSettings = router.current.name === "settings";
    const subActive = router.settingsSubScreenActive;
    const seq = router.transitionSeq;

    untrack(() => {
      if (!onSettings || seq !== lastHandledSeq) return;
      if (subActive === lastAppliedSettingsSub) return;
      lastAppliedSettingsSub = subActive;

      const wasMidFlight = transitioning;
      const startX = wasMidFlight && chromeLayerEl ? readElementTranslateX(chromeLayerEl) : 0;
      cancelActiveSlides();
      const token = transitionToken;
      transitioning = true;

      if (subActive) {
        chromeLayerHidden = false;
        runPairedSlide(chromeLayerEl, null, "forward", startX, null, () => {
          if (token !== transitionToken) return;
          chromeLayerHidden = true;
          transitioning = false;
        });
      } else {
        chromeLayerHidden = false;
        runPairedSlide(null, chromeLayerEl, "back", 0, wasMidFlight ? startX : null, () => {
          if (token !== transitionToken) return;
          chromeLayerHidden = false;
          transitioning = false;
        });
      }
    });
  });

  $effect(() => {
    const pulse = router.scrollTopPulse;
    if (pulse <= 0) return;
    const pane = getActiveScrollPane();
    if (pane) {
      pane.scrollTo({ top: 0, behavior: prefersReducedMotion() ? "auto" : "smooth" });
    }
  });
</script><div class="app-canvas relative h-full w-full overflow-hidden">
  <AppBackgroundLayer active={!isReader || transitioning} />

  <div
    bind:this={chromeLayerEl}
    data-route-shell
    class="route-layer z-10 flex flex-col"
    class:is-layer-hidden={chromeLayerHidden}
    inert={chromeLayerHidden}
    aria-hidden={chromeLayerHidden}
  >
    <AppHeader logoHidden={introActive} />

    <main class="relative z-10 min-h-0 min-w-0 flex-1 overflow-hidden">
      {#each PRELOADED_ROUTES as pageName (pageName)}
        {@const isActive = !chromeLayerHidden && activeChromePaneId === pageName}
        {@const isExiting = exitingChromePaneId === pageName}
        {@const isVisible = isActive || isExiting}
        {#if preloadReady || isVisible || router.current.name === pageName}
          <div
            use:bindPreloadedPane={pageName}
            data-route-shell
            data-active-scroll-pane={isActive ? "true" : undefined}
            class="route-pane main-scroll-area chrome-main-scroll overflow-y-auto overflow-x-hidden overscroll-none touch-pan-y"
            class:is-pane-active={isActive}
            class:is-pane-hidden={!isVisible}
            inert={!isActive}
            aria-hidden={!isVisible}
          >
            {#if pageName === "home"}
              <Home />
            {:else if pageName === "sources"}
              <Sources
                initialQuery={router.current.name === "sources"
                  ? (router.current.initialQuery ?? "")
                  : ""}
              />
            {:else if pageName === "bookmarks"}
              <Bookmarks />
            {:else if pageName === "history"}
              <History />
            {:else if pageName === "search"}
              <Search />
            {:else if pageName === "settings"}
              <Settings
                focusSection={router.current.name === "settings"
                  ? router.current.section
                  : undefined}
                subTarget={router.current.name === "settings"
                  ? router.current.subTarget
                  : undefined}
              />
            {/if}
          </div>
        {/if}
      {/each}

      {#each chromeDynamicEntries as entry (entry.uid)}
        {@const isActive = !chromeLayerHidden && activeChromePaneId === `dyn:${entry.uid}`}
        {@const isExiting = exitingChromePaneId === `dyn:${entry.uid}`}
        <div
          use:bindDynamicPane={entry.uid}
          data-route-shell
          data-active-scroll-pane={isActive ? "true" : undefined}
          class="route-pane main-scroll-area chrome-main-scroll overflow-y-auto overflow-x-hidden overscroll-none touch-pan-y"
          class:is-pane-active={isActive && !transitioning}
          class:route-pane-enter-right={isActive && transitioning && router.transitionDir === "forward"}
          class:route-pane-enter-left={isActive && transitioning && router.transitionDir === "back"}
          class:is-pane-hidden={!isActive && !isExiting}
          inert={!isActive}
          aria-hidden={!isActive && !isExiting}
        >
          <Manga id={entry.route.id} />
        </div>
      {/each}
    </main>
  </div>

  {#if fullscreenEntries.length > 0}
    <div class="route-layer pointer-events-none z-[25]">
      {#each fullscreenEntries as entry (entry.uid)}
        {@const isActive = activeFullscreenUid === entry.uid}
        {@const isExiting = exitingFullscreenUid === entry.uid}
        {@const entryIsReader = entry.route.name === "reader"}
        <div
          use:bindDynamicPane={entry.uid}
          data-route-shell
          data-active-scroll-pane={isActive && !entryIsReader ? "true" : undefined}
          class="route-pane route-subscreen-surface {entryIsReader
            ? 'overflow-hidden overscroll-none'
            : 'main-scroll-area overflow-y-auto overflow-x-hidden overscroll-none touch-pan-y'}"
          class:is-pane-active={isActive && !transitioning}
          class:route-pane-enter-right={isActive && transitioning && router.transitionDir === "forward"}
          class:route-pane-enter-left={isActive && transitioning && router.transitionDir === "back"}
          class:is-pane-hidden={!isActive && !isExiting}
          inert={!isActive}
          aria-hidden={!isActive && !isExiting}
        >
          {#if entry.route.name === "reader"}
            <Reader
              mangaId={entry.route.mangaId}
              chapterUrl={entry.route.chapterUrl}
              initialScrollRatio={entry.route.scrollRatio ?? 0}
              initialPageIndex={entry.route.pageIndex ?? 0}
            />
          {:else}
            <Browse
              url={entry.route.url}
              sourceId={entry.route.sourceId}
              initialCatalog={entry.route.initialCatalog}
              initialTag={entry.route.initialTag}
            />
          {/if}
        </div>
      {/each}
    </div>
  {/if}

  <NavFab mode="global" visible={showGlobalFab} />

  <NotificationDrawer />
  <CanvasProgressOverlay />
  <HeroTransitionLayer />
  <RandomMangaModal />
  <FetchFailureModal />

  {#if !isReader}
    <UpdatePromptModal />
  {/if}

  <GlassDialog open={!introActive && Boolean(crashRecovery)} onClose={dismissCrashRecovery}>
    {#if crashRecovery}
      <h2 class="text-[16px] font-bold" style="color: var(--text);">
        {t.crashRecoveryTitle}
      </h2>
      <p class="mt-2 text-[13px] leading-relaxed" style="color: var(--text-muted);">
        {t.crashRecoveryDesc(crashRecovery.mangaTitle, crashRecovery.chapterName)}
      </p>
      <div class="mt-5 flex justify-end gap-2">
        <button
          type="button"
          use:pressable
          onclick={dismissCrashRecovery}
          class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px]"
        >
          {t.dismissUpdate}
        </button>
        <button
          type="button"
          use:pressable
          onclick={resumeCrashRecovery}
          class="btn-primary press-spring h-10 rounded-[12px] px-4 text-[13px]"
        >
          {t.crashRecoveryResume}
        </button>
      </div>
    {/if}
  </GlassDialog>

  {#if introActive}
    <AppIntroSplash bootReady={bootReadyPromise} onComplete={handleIntroComplete} />
  {/if}

  <ToastContainer />
</div>
