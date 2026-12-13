<script lang="ts">
  import { onMount } from "svelte";
  import { api, formatAppError } from "./lib/api";
  import AppHeader from "./lib/components/AppHeader.svelte";
  import HeroTransitionLayer from "./lib/components/HeroTransitionLayer.svelte";
  import NavFab from "./lib/components/NavFab.svelte";
  import NotificationDrawer from "./lib/components/NotificationDrawer.svelte";
  import RandomMangaModal from "./lib/components/RandomMangaModal.svelte";
  import ToastContainer from "./lib/components/ToastContainer.svelte";
  import UpdatePromptModal from "./lib/components/UpdatePromptModal.svelte";
  import { backdropFade, prefersReducedMotion, viewReveal } from "./lib/motion";
  import { appReleaseStore } from "./lib/stores/appRelease.svelte";
  import { deviceEnv } from "./lib/stores/deviceEnv.svelte";
  import { libraryCache } from "./lib/stores/libraryCache.svelte";
  import { notificationsStore } from "./lib/stores/notifications.svelte";
  import { readingNotificationStore } from "./lib/stores/readingNotification.svelte";
  import { router } from "./lib/stores/router.svelte";
  import { settingsStore } from "./lib/stores/settings.svelte";
  import { toasts } from "./lib/stores/toast.svelte";
  import { updatesStore } from "./lib/stores/updates.svelte";
  import { installGlobalTouchClickGuard } from "./lib/touchGuard";
  import { classifyUrlInput } from "./lib/urlInput";
  import Bookmarks from "./pages/Bookmarks.svelte";
  import Browse from "./pages/Browse.svelte";
  import History from "./pages/History.svelte";
  import Home from "./pages/Home.svelte";
  import Manga from "./pages/Manga.svelte";
  import Reader from "./pages/Reader.svelte";
  import Settings from "./pages/Settings.svelte";
  import Sources from "./pages/Sources.svelte";

  let mainEl = $state<HTMLElement | null>(null);
  let resolveBootReady: (() => void) | null = null;
  const bootReadyPromise = new Promise<void>((resolve) => {
    resolveBootReady = resolve;
  });

  onMount(() => {
    router.installBackBridge();
    const stopTouchGuard = installGlobalTouchClickGuard();
    const coreInit = Promise.allSettled([deviceEnv.init(), settingsStore.init()]);
    void coreInit.finally(() => {
      resolveBootReady?.();
      resolveBootReady = null;
    });
    void updatesStore.init();
    void notificationsStore.init();
    void appReleaseStore.init();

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
      try {
        const res = await api.resolveUrl(classified.url);
        if (seq !== incomingUrlSeq) return;
        if (res.kind === "catalog" && res.catalog) {
          libraryCache.invalidateSources();
          router.goBrowse(res.catalog.url, res.catalog, false, res.catalog.sourceId ?? undefined);
        } else if (res.manga) {
          libraryCache.setMangaDetail(res.manga);
          libraryCache.invalidateSources();
          if (res.startAt) {
            router.goReader(res.manga.id, res.startAt.url);
          } else {
            router.goManga(res.manga.id);
          }
        }
      } catch (err) {
        if (seq !== incomingUrlSeq) return;
        toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 4500);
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
      stopTouchGuard();
      resolveBootReady?.();
      resolveBootReady = null;
      stopReadingNotifDeepLinks();
      window.removeEventListener("rtmaga:incoming-url", onIncomingUrlEvent);
      document.removeEventListener("visibilitychange", syncVisibility);
      window.removeEventListener("error", onWindowError);
      window.removeEventListener("unhandledrejection", onUnhandledRejection);
    };
  });

  const isReader = $derived(router.current.name === "reader");
  const isBrowse = $derived(router.current.name === "browse");
  const isSettingsSubScreen = $derived(
    router.current.name === "settings" && router.settingsSubScreenActive
  );
  const showAppHeader = $derived(!isReader && !isBrowse && !isSettingsSubScreen);
  const showGlobalFab = $derived(!isReader && !isSettingsSubScreen);

  const routeViewKey = $derived(() => {
    const r = router.current;
    if (r.name === "manga") return `manga:${r.id}`;
    if (r.name === "browse") return `browse:${r.sourceId ?? ""}:${r.url}`;
    return r.name;
  });

  $effect(() => {
    void router.current.name;
    void router.navPulse;
    if (router.current.name !== "settings") {
      router.settingsSubScreenActive = false;
    }
    if (mainEl && !isReader) {
      mainEl.scrollTop = 0;
    }
  });

  $effect(() => {
    const pulse = router.scrollTopPulse;
    if (pulse <= 0) return;
    if (mainEl && !isReader) {
      mainEl.scrollTo({ top: 0, behavior: prefersReducedMotion() ? "auto" : "smooth" });
    }
  });
</script>

<div class="app-canvas flex h-full w-full flex-col overflow-hidden">
  {#if showAppHeader}
    <AppHeader />
  {/if}

  <main
    bind:this={mainEl}
    class="relative min-h-0 min-w-0 flex-1 {isReader
      ? 'overflow-hidden overscroll-none'
      : 'main-scroll-area overflow-y-auto overflow-x-hidden overscroll-none touch-pan-y'}"
  >
    {#if router.current.name === "reader"}
      <div in:backdropFade|local={{ duration: 150 }} class="h-full w-full">
        <Reader
          mangaId={router.current.mangaId}
          chapterUrl={router.current.chapterUrl}
          initialScrollRatio={router.current.scrollRatio ?? 0}
          initialPageIndex={router.current.pageIndex ?? 0}
        />
      </div>
    {:else}
      {#key routeViewKey()}
        <div
          data-route-shell
          in:viewReveal|local={{ duration: 165, y: 6 }}
          class="min-h-full w-full"
        >
          {#if router.current.name === "home"}
            <Home />
          {:else if router.current.name === "sources"}
            <Sources initialQuery={router.current.initialQuery} />
          {:else if router.current.name === "browse"}
            <Browse
              url={router.current.url}
              sourceId={router.current.sourceId}
              initialCatalog={router.current.initialCatalog}
              initialTag={router.current.initialTag}
            />
          {:else if router.current.name === "bookmarks"}
            <Bookmarks />
          {:else if router.current.name === "manga"}
            <Manga id={router.current.id} />
          {:else if router.current.name === "history"}
            <History />
          {:else if router.current.name === "search"}
            <div class="min-h-full w-full"></div>
          {:else if router.current.name === "settings"}
            <Settings focusSection={router.current.section} subTarget={router.current.subTarget} />
          {/if}
        </div>
      {/key}
    {/if}
  </main>

  <NavFab mode="global" visible={showGlobalFab} />

  <NotificationDrawer />
  <HeroTransitionLayer />
  <RandomMangaModal />

  {#if !isReader}
    <UpdatePromptModal />
  {/if}

  <ToastContainer />
</div>
