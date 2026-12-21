import { api } from "../api";
import {
  FetchFailureQueueController,
  parseFetchFailure,
  type FailureDialogEntry,
} from "../fetchFailureModel";
import { FETCH_FAILURE_STRINGS } from "../fetchFailureStrings";
import { libraryCache } from "./libraryCache.svelte";
import { toasts } from "./toast.svelte";

interface WebViewNavDetail {
  mangaId?: number;
  url?: string;
  title?: string;
}

interface WebViewBookmarkDetail {
  mangaId?: number;
  bookmarked?: boolean;
}

function createFetchFailureStore() {
  const controller = new FetchFailureQueueController();
  let active = $state<FailureDialogEntry | null>(null);
  let busy = $state(false);
  let initialized = false;

  function sync() {
    active = controller.active;
  }

  function readerLabels() {
    return {
      close: FETCH_FAILURE_STRINGS.readerCloseBtn,
      bookmark: FETCH_FAILURE_STRINGS.readerBookmarkBtn,
      bookmarked: FETCH_FAILURE_STRINGS.readerBookmarkedBtn,
      tryNormal: FETCH_FAILURE_STRINGS.tryNormalModeBtn,
    };
  }

  function init(): () => void {
    if (initialized || typeof window === "undefined") {
      return () => {};
    }
    initialized = true;

    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        const retry = controller.consumeForegroundRetry();
        if (retry) {
          retry();
        }
      }
    };

    const onWebViewNav = (event: Event) => {
      const detail = (event as CustomEvent<WebViewNavDetail>).detail;
      if (detail && typeof detail.mangaId === "number" && detail.url) {
        void api
          .recordWebViewReaderProgress(detail.mangaId, detail.url, detail.title ?? "")
          .then(() => {
            libraryCache.invalidate();
            libraryCache.invalidateSources();
          })
          .catch(() => {});
      }
    };

    const onWebViewBookmark = (event: Event) => {
      const detail = (event as CustomEvent<WebViewBookmarkDetail>).detail;
      if (detail && typeof detail.mangaId === "number") {
        void api
          .toggleBookmark(detail.mangaId)
          .then(() => {
            libraryCache.invalidateBookmarks();
            libraryCache.invalidate();
          })
          .catch(() => {});
      }
    };

    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("rtmaga:webview-reader-nav", onWebViewNav);
    window.addEventListener("rtmaga:webview-reader-bookmark", onWebViewBookmark);

    return () => {
      initialized = false;
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("rtmaga:webview-reader-nav", onWebViewNav);
      window.removeEventListener("rtmaga:webview-reader-bookmark", onWebViewBookmark);
    };
  }

  async function openWebViewReaderNow(
    url: string,
    opts?: { mangaId?: number; onTryNormalMode?: (finalUrl: string) => void }
  ): Promise<void> {
    try {
      const outcome = await api.openWebViewReader(url, opts?.mangaId ?? null, readerLabels());
      libraryCache.invalidate();
      libraryCache.invalidateBookmarks();
      libraryCache.invalidateSources();
      if (outcome.error) {
        toasts.push(FETCH_FAILURE_STRINGS.webviewUnavailableBody, "error", 4200);
        return;
      }
      if (outcome.action === "normal_mode") {
        toasts.push(FETCH_FAILURE_STRINGS.normalModeRestoredToast, "info", 2400);
        opts?.onTryNormalMode?.(outcome.finalUrl || url);
      }
    } catch {
      toasts.push(FETCH_FAILURE_STRINGS.webviewUnavailableBody, "error", 4200);
    }
  }

  async function maybeOpenInWebViewMode(
    url: string,
    opts?: { mangaId?: number; onTryNormalMode?: (finalUrl: string) => void }
  ): Promise<boolean> {
    if (!url || !/^https?:\/\//i.test(url)) return false;
    try {
      const mode = await api.getHostReadMode(url);
      if (mode === "webview") {
        await openWebViewReaderNow(url, opts);
        return true;
      }
      return false;
    } catch {
      return false;
    }
  }

  async function tryNormalModeForUrl(url: string, onRetry?: () => void): Promise<void> {
    try {
      await api.clearHostReadMode(url);
      controller.clearUrlCancelled(url);
      toasts.push(FETCH_FAILURE_STRINGS.normalModeRestoredToast, "info", 2400);
      onRetry?.();
    } catch {
      toasts.push(FETCH_FAILURE_STRINGS.otherErrorTitle, "error", 2800);
    }
  }

  function handleFetchError(
    err: unknown,
    url: string,
    onRetry?: () => void,
    opts?: { mangaId?: number; explicitRetry?: boolean }
  ): boolean {
    const failure = parseFetchFailure(err);
    if (!failure) return false;
    if (failure.kind === "metadataMissing") return true;

    if (failure.kind === "other" && !failure.is_offline && !failure.is_timeout && !failure.webview_unavailable) {
      toasts.push(`${FETCH_FAILURE_STRINGS.otherErrorTitle}: ${failure.detail || url}`, "error", 4200);
      return true;
    }

    const wrappedRetry = onRetry
      ? () => {
          controller.clearUrlCancelled(url);
          onRetry();
        }
      : undefined;

    controller.enqueue(failure, url, wrappedRetry, opts);
    sync();
    return true;
  }

  async function copyDnsHost(): Promise<void> {
    try {
      await navigator.clipboard.writeText(FETCH_FAILURE_STRINGS.dnsPrimaryHost);
      toasts.push(FETCH_FAILURE_STRINGS.copiedHostToast, "success", 2200);
    } catch {
      toasts.push(FETCH_FAILURE_STRINGS.dnsPrimaryHost, "info", 2600);
    }
  }

  async function openNetworkSettings(): Promise<void> {
    const current = controller.active;
    if (current?.onRetry) {
      const retryFn = current.onRetry;
      const host = current.host;
      controller.armForegroundRetry(() => {
        if (host) controller.resetHostNetworkPrompt(host);
        controller.dismissActive(false);
        sync();
        retryFn();
      });
    }
    try {
      await api.openNetworkSettings();
    } catch {
      toasts.push(FETCH_FAILURE_STRINGS.otherErrorTitle, "error", 3200);
    }
  }

  function retryActive(): void {
    if (busy) return;
    const prev = controller.retryActive();
    sync();
    prev?.onRetry?.();
  }

  function cancelActive(): void {
    if (busy) return;
    controller.dismissActive(true);
    sync();
  }

  async function startChallenge(): Promise<void> {
    const current = controller.active;
    if (!current || busy) return;
    busy = true;
    try {
      const reply = await api.solveHostChallenge(current.url, FETCH_FAILURE_STRINGS.cancelBtn);
      if (reply.verified) {
        const prev = controller.retryActive();
        sync();
        toasts.push(FETCH_FAILURE_STRINGS.challengeVerifiedToast, "success", 2400);
        prev?.onRetry?.();
        return;
      }
      if (reply.timedOut) {
        controller.replaceActiveVariant("challengeTimedOut");
        sync();
        return;
      }
      if (reply.webviewError) {
        controller.replaceActiveVariant("webviewUnavailable");
        sync();
        return;
      }
      controller.dismissActive(true);
      sync();
    } catch {
      controller.replaceActiveVariant("webviewUnavailable");
      sync();
    } finally {
      busy = false;
    }
  }

  async function confirmCanvasWebView(): Promise<void> {
    const current = controller.active;
    if (!current || busy) return;
    busy = true;
    try {
      await api.setHostReadMode(current.url, "webview");
      const prev = controller.dismissActive(false);
      sync();
      if (prev) {
        await openWebViewReaderNow(prev.url, {
          mangaId: prev.mangaId,
          onTryNormalMode: () => prev.onRetry?.(),
        });
      }
    } catch {
      toasts.push(FETCH_FAILURE_STRINGS.webviewUnavailableBody, "error", 4000);
    } finally {
      busy = false;
    }
  }

  function clearCancelled(url: string): void {
    controller.clearUrlCancelled(url);
  }

  return {
    get active() {
      return active;
    },
    get busy() {
      return busy;
    },
    init,
    handleFetchError,
    maybeOpenInWebViewMode,
    openWebViewReaderNow,
    tryNormalModeForUrl,
    copyDnsHost,
    openNetworkSettings,
    retryActive,
    cancelActive,
    startChallenge,
    confirmCanvasWebView,
    clearCancelled,
  };
}

export const fetchFailureStore = createFetchFailureStore();
