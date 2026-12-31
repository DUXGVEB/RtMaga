import { api, formatAppError } from "../api";
import {
  FetchFailureQueueController,
  parseFetchFailure,
  parseSourceAuthFailure,
  type FailureDialogEntry,
} from "../fetchFailureModel";
import { getFetchFailureStrings } from "../fetchFailureStrings";
import {
  WebViewTranslateBridge,
  type WebViewTranslateCancelDetail,
  type WebViewTranslateCaptureDetail,
} from "../webviewTranslateBridge";
import { libraryCache } from "./libraryCache.svelte";
import { settingsStore } from "./settings.svelte";
import { toasts } from "./toast.svelte";

interface WebViewNavDetail {
  mangaId?: number;
  url?: string;
  title?: string;
  scrollRatio?: number;
  migratedOriginHost?: string;
}

interface WebViewBookmarkDetail {
  mangaId?: number;
  bookmarked?: boolean;
}

export interface WebViewTranslateSettingsSession {
  sessionId: string;
  mangaId: number;
  chapterUrl: string;
  mangaTitle: string;
  dirty: boolean;
}

function createFetchFailureStore() {
  const controller = new FetchFailureQueueController();
  let active = $state<FailureDialogEntry | null>(null);
  let busy = $state(false);
  let urlToWebViewOpen = $state(false);
  let webViewTranslateSettings = $state<WebViewTranslateSettingsSession | null>(null);
  let initialized = false;

  function sync() {
    active = controller.active;
  }

  function s() {
    return getFetchFailureStrings(settingsStore.value.language);
  }

  function readerLabels() {
    const str = s();
    return {
      close: str.readerCloseBtn,
      bookmark: str.readerBookmarkBtn,
      bookmarked: str.readerBookmarkedBtn,
      tryNormal: str.tryNormalModeBtn,
      translate: str.readerTranslateBtn,
      translating: str.readerTranslatingStatus,
      translateOn: str.readerTranslateOnStatus,
      noText: str.readerTranslateNoTextStatus,
    };
  }

  const translateBridge = new WebViewTranslateBridge({
    translateSnapshot: (mangaId, chapterUrl, imagePath) =>
      api.translateWebViewSnapshot(mangaId, chapterUrl, imagePath),
    cancelTranslate: () => api.cancelWebViewSnapshotTranslate(),
    updateOverlay: (sessionId, seq, renderJson, statusText, errorText) =>
      api.updateReaderWebViewOverlay(sessionId, seq, renderJson, statusText, errorText),
    formatError: (err) => {
      const f = formatAppError(err, settingsStore.value.language);
      return f.detail || f.title;
    },
    statusNoText: () => s().readerTranslateNoTextStatus,
    statusDone: (count) => s().readerTranslateDoneStatus(count),
    statusReady: () => s().readerTranslateOnStatus,
  });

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
        const targetMangaId = detail.mangaId;
        void api
          .recordWebViewReaderProgress(
            targetMangaId,
            detail.url,
            detail.title ?? "",
            typeof detail.scrollRatio === "number" ? detail.scrollRatio : 0,
            typeof detail.migratedOriginHost === "string" ? detail.migratedOriginHost : undefined
          )
          .then(() => {
            libraryCache.removeMangaDetail(targetMangaId);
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

    const onWebViewTranslateCapture = (event: Event) => {
      const detail = (event as CustomEvent<WebViewTranslateCaptureDetail>).detail;
      void translateBridge.handleCapture(detail);
    };

    const onWebViewTranslateCancel = (event: Event) => {
      const detail = (event as CustomEvent<WebViewTranslateCancelDetail>).detail;
      translateBridge.handleCancel(detail);
    };

    const onWebViewOpenSettings = (event: Event) => {
      const detail = (
        event as CustomEvent<{
          sessionId?: string;
          mangaId?: number;
          chapterUrl?: string;
          mangaTitle?: string;
        }>
      ).detail;
      const sessionId = detail?.sessionId?.trim();
      if (!sessionId) return;
      webViewTranslateSettings = {
        sessionId,
        mangaId: typeof detail.mangaId === "number" ? detail.mangaId : 0,
        chapterUrl: detail.chapterUrl?.trim() ?? "",
        mangaTitle: detail.mangaTitle?.trim() ?? "",
        dirty: false,
      };
    };

    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("rtmaga:webview-reader-nav", onWebViewNav);
    window.addEventListener("rtmaga:webview-reader-bookmark", onWebViewBookmark);
    window.addEventListener("rtmaga:webview-reader-translate-capture", onWebViewTranslateCapture);
    window.addEventListener("rtmaga:webview-reader-translate-cancel", onWebViewTranslateCancel);
    window.addEventListener("rtmaga:webview-reader-open-settings", onWebViewOpenSettings);

    return () => {
      initialized = false;
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("rtmaga:webview-reader-nav", onWebViewNav);
      window.removeEventListener("rtmaga:webview-reader-bookmark", onWebViewBookmark);
      window.removeEventListener(
        "rtmaga:webview-reader-translate-capture",
        onWebViewTranslateCapture
      );
      window.removeEventListener(
        "rtmaga:webview-reader-translate-cancel",
        onWebViewTranslateCancel
      );
      window.removeEventListener("rtmaga:webview-reader-open-settings", onWebViewOpenSettings);
    };
  }

  function openUrlToWebViewModal(): void {
    urlToWebViewOpen = true;
  }

  function closeUrlToWebViewModal(): void {
    urlToWebViewOpen = false;
  }

  function markWebViewTranslateSettingsDirty(): void {
    if (webViewTranslateSettings) {
      webViewTranslateSettings = {
        ...webViewTranslateSettings,
        dirty: true,
      };
    }
  }

  function closeWebViewTranslateSettings(retranslateNow = false): void {
    const cur = webViewTranslateSettings;
    webViewTranslateSettings = null;
    if (cur) {
      const shouldRetranslate = retranslateNow || cur.dirty;
      void settingsStore
        .flush()
        .catch(() => {})
        .finally(() => {
          void api.resumeReaderWebView(cur.sessionId, shouldRetranslate).catch(() => {});
        });
    }
  }

  async function openDirectUrlInWebView(rawUrl: string): Promise<{ ok: boolean; error?: string }> {
    try {
      const outcome = await api.openWebViewReader(rawUrl, null, readerLabels());
      webViewTranslateSettings = null;
      if (outcome.mangaId > 0) {
        libraryCache.removeMangaDetail(outcome.mangaId);
      }
      libraryCache.invalidate();
      libraryCache.invalidateBookmarks();
      libraryCache.invalidateSources();
      if (outcome.error) {
        return { ok: false, error: s().webviewUnavailableBody };
      }
      return { ok: true };
    } catch (err) {
      webViewTranslateSettings = null;
      const formatted = formatAppError(err, settingsStore.value.language);
      return { ok: false, error: formatted.detail || formatted.title };
    }
  }

  async function openWebViewReaderNow(
    url: string,
    opts?: { mangaId?: number; onTryNormalMode?: (finalUrl: string) => void }
  ): Promise<void> {
    try {
      const outcome = await api.openWebViewReader(url, opts?.mangaId ?? null, readerLabels());
      webViewTranslateSettings = null;
      if (outcome.mangaId > 0) {
        libraryCache.removeMangaDetail(outcome.mangaId);
      }
      libraryCache.invalidate();
      libraryCache.invalidateBookmarks();
      libraryCache.invalidateSources();
      if (outcome.error) {
        toasts.push(s().webviewUnavailableBody, "error", 4200);
        return;
      }
      if (outcome.action === "normal_mode") {
        toasts.push(s().normalModeRestoredToast, "info", 2400);
        opts?.onTryNormalMode?.(outcome.finalUrl || url);
      }
    } catch (err) {
      webViewTranslateSettings = null;
      const formatted = formatAppError(err, settingsStore.value.language);
      toasts.push(formatted.detail || s().webviewUnavailableBody, "error", 4200);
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
      controller.clearChallengeAttempt(url);
      toasts.push(s().normalModeRestoredToast, "info", 2400);
      onRetry?.();
    } catch {
      toasts.push(s().otherErrorTitle, "error", 2800);
    }
  }

  function handleFetchError(
    err: unknown,
    url: string,
    onRetry?: () => void,
    opts?: { mangaId?: number; explicitRetry?: boolean }
  ): boolean {
    const failure = parseFetchFailure(err) ?? parseSourceAuthFailure(err, url);
    if (!failure) return false;
    if (failure.kind === "metadataMissing") return true;

    if (failure.kind === "other" && !failure.is_offline && !failure.is_timeout && !failure.webview_unavailable) {
      toasts.push(`${s().otherErrorTitle}: ${failure.detail || url}`, "error", 4200);
      return true;
    }

    const wrappedRetry = onRetry
      ? () => {
          controller.clearUrlCancelled(url);
          onRetry();
        }
      : undefined;

    const enqueued = controller.enqueue(failure, url, wrappedRetry, opts);
    sync();
    return enqueued !== null;
  }

  function handleSourceError(
    err: unknown,
    url: string,
    onRetry?: () => void,
    opts?: { explicitRetry?: boolean }
  ): boolean {
    return handleFetchError(err, url, onRetry, opts);
  }

  async function copyDnsHost(): Promise<void> {
    const str = s();
    try {
      await navigator.clipboard.writeText(str.dnsPrimaryHost);
      toasts.push(str.copiedHostToast, "success", 2200);
    } catch {
      toasts.push(str.dnsPrimaryHost, "info", 2600);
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
      toasts.push(s().otherErrorTitle, "error", 3200);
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
      const str = s();
      const reply = await api.solveHostChallenge(
        current.url,
        str.cancelBtn,
        str.challengeDoneBtn
      );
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
      if (reply.cancelled && !reply.verified) {
        controller.dismissActive(true);
        sync();
        return;
      }
      controller.replaceActiveVariant("challengeConfirm", {
        finalUrl: reply.finalUrl || current.url,
        userAgent: reply.userAgent || "",
        expiresInSecs: reply.expiresInSecs || 7200,
      });
      sync();
    } catch {
      controller.replaceActiveVariant("webviewUnavailable");
      sync();
    } finally {
      busy = false;
    }
  }

  async function confirmChallengeVerified(): Promise<void> {
    const current = controller.active;
    if (!current || busy) return;
    busy = true;
    try {
      const meta = current.challengeMeta;
      await api.confirmHostChallenge(
        current.url,
        meta?.finalUrl ?? current.url,
        meta?.userAgent ?? null,
        meta?.expiresInSecs ?? 7200
      );
      controller.markChallengeConfirmedAttempt(current.url, current.host);
      const prev = controller.retryActive();
      sync();
      toasts.push(s().challengeVerifiedToast, "success", 2000);
      prev?.onRetry?.();
    } catch {
      controller.replaceActiveVariant("webviewUnavailable");
      sync();
    } finally {
      busy = false;
    }
  }

  async function declineChallengeConfirm(): Promise<void> {
    const current = controller.active;
    if (!current || busy) return;
    controller.replaceActiveVariant("challenge");
    sync();
    await startChallenge();
  }

  async function confirmChallengeBrowserFallback(): Promise<void> {
    const current = controller.active;
    if (!current || busy) return;
    busy = true;
    try {
      controller.clearChallengeAttempt(current.url, current.host);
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
      toasts.push(s().webviewUnavailableBody, "error", 4000);
    } finally {
      busy = false;
    }
  }

  function openChallengeForUrl(url: string, onRetry?: () => void, mangaId?: number): void {
    const host = (() => {
      try {
        return new URL(url).hostname.toLowerCase();
      } catch {
        return "";
      }
    })();
    controller.enqueue(
      { kind: "challenge", url, host, status: null, markers: [] },
      url,
      onRetry,
      { mangaId, explicitRetry: true }
    );
    sync();
  }

  function clearChallengeAttempt(url: string): void {
    controller.clearChallengeAttempt(url);
  }

  function clearLoginAttempt(url: string, host?: string): void {
    controller.clearLoginRetryAttempt(url, host);
  }

  async function startHostLogin(): Promise<void> {
    const current = controller.active;
    if (!current || busy) return;
    busy = true;
    try {
      const str = s();
      const outcome = await api.openHostLogin(current.url, {
        close: str.loginCloseBtn,
        done: str.loginDoneBtn,
        httpsOnlyNotice: str.loginHttpsOnlyNotice,
        googleBlockedNotice: str.loginGoogleBlockedBody,
        offlineNotice: str.loginOfflineNotice,
      });
      if (outcome.status === "cancelled") {
        controller.dismissActive(true);
        sync();
        return;
      }
      if (outcome.status === "google_blocked") {
        controller.replaceActiveVariant("loginGoogleBlocked");
        sync();
        return;
      }
      if (outcome.status === "timed_out") {
        controller.replaceActiveVariant("loginTimedOut");
        sync();
        return;
      }
      if (outcome.status === "network_error") {
        controller.replaceActiveVariant("offline");
        sync();
        return;
      }
      if (outcome.status === "webview_error") {
        controller.replaceActiveVariant("webviewUnavailable");
        sync();
        return;
      }
      if (!outcome.hasCredentials) {
        controller.replaceActiveVariant("loginNotDetected");
        sync();
        return;
      }
      controller.markLoginRetryAttempt(current.url, current.host);
      const prev = controller.retryActive();
      sync();
      prev?.onRetry?.();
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
      toasts.push(s().webviewUnavailableBody, "error", 4000);
    } finally {
      busy = false;
    }
  }

  async function confirmCanvasAppReader(): Promise<void> {
    const current = controller.active;
    if (!current || busy) return;
    const htmlCount =
      current.failure.kind === "canvasProtected"
        ? (current.failure.html_image_count ?? 0)
        : 0;
    if (htmlCount <= 0) return;
    busy = true;
    try {
      if (current.mangaId !== undefined) {
        await api.setChapterCanvasHtmlOnly(current.mangaId, current.url);
      }
      if (typeof window !== "undefined") {
        window.dispatchEvent(
          new CustomEvent("rtmaga:canvas-html-only", { detail: { url: current.url } })
        );
      }
      const prev = controller.retryActive();
      sync();
      prev?.onRetry?.();
    } catch {
      toasts.push(s().otherErrorTitle, "error", 3600);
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
    get urlToWebViewOpen() {
      return urlToWebViewOpen;
    },
    get webViewTranslateSettings() {
      return webViewTranslateSettings;
    },
    init,
    handleFetchError,
    handleSourceError,
    maybeOpenInWebViewMode,
    openWebViewReaderNow,
    openDirectUrlInWebView,
    openUrlToWebViewModal,
    closeUrlToWebViewModal,
    markWebViewTranslateSettingsDirty,
    closeWebViewTranslateSettings,
    tryNormalModeForUrl,
    copyDnsHost,
    openNetworkSettings,
    retryActive,
    cancelActive,
    startChallenge,
    confirmChallengeVerified,
    declineChallengeConfirm,
    confirmChallengeBrowserFallback,
    openChallengeForUrl,
    clearChallengeAttempt,
    clearLoginAttempt,
    startHostLogin,
    confirmCanvasWebView,
    confirmCanvasAppReader,
    clearCancelled,
  };
}

export const fetchFailureStore = createFetchFailureStore();
