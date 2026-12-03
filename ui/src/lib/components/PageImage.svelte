<script lang="ts">
  import { AlertCircle, RotateCcw } from "lucide-svelte";
  import { imgProxyUrl } from "../api";
  import { viewReveal } from "../motion";
  import type { PageLoadMode } from "../readerLayout";
  import { settingsStore } from "../stores/settings.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";
  import ReaderAiOverlay from "./ReaderAiOverlay.svelte";

  const BACKOFF_DELAYS_MS = [600, 1500, 3000];

  let {
    token,
    index,
    pageKey = "",
    loadMode = "idle",
    horizontal = false,
    continuousHorizontal = false,
    pageGapPx = 8,
    dimEnabled = false,
    dimBrightness = 1,
    snapPage = false,
    snapStopAlways = false,
    groupPageCount = 1,
    skipBroken = false,
    bubbleZoomEnabled = false,
    translationEnabled = false,
    peekOriginal = false,
    activeBubbleKey = null,
    onImageLoaded,
  }: {
    token: string;
    index: number;
    pageKey?: string;
    loadMode?: PageLoadMode;
    horizontal?: boolean;
    continuousHorizontal?: boolean;
    pageGapPx?: number;
    dimEnabled?: boolean;
    dimBrightness?: number;
    snapPage?: boolean;
    snapStopAlways?: boolean;
    groupPageCount?: number;
    skipBroken?: boolean;
    bubbleZoomEnabled?: boolean;
    translationEnabled?: boolean;
    peekOriginal?: boolean;
    activeBubbleKey?: string | null;
    onImageLoaded?: (info: { index: number; width: number; height: number }) => void;
  } = $props();

  let containerEl = $state<HTMLDivElement | null>(null);
  let imgEl = $state<HTMLImageElement | null>(null);
  let imgOverlayBox = $state<{ left: number; top: number; width: number; height: number } | null>(
    null
  );
  let shouldLoad = $state(false);
  let lockedPriority = $state<"high" | "prefetch">("high");
  let loaded = $state(false);
  let failed = $state(false);
  let retryCount = $state(0);
  let autoAttempts = $state(0);
  let knownAspect = $state<number | null>(null);
  let retryTimer: number | null = null;
  let overlayRaf: number | null = null;
  let imageGen = 0;
  let abortingLoad = false;
  let lastToken = "";

  function clearPendingRetryAndRaf() {
    if (retryTimer !== null) {
      window.clearTimeout(retryTimer);
      retryTimer = null;
    }
    if (overlayRaf !== null) {
      window.cancelAnimationFrame(overlayRaf);
      overlayRaf = null;
    }
  }

  function abortInFlightImage() {
    clearPendingRetryAndRaf();
    if (imgEl && !loaded) {
      abortingLoad = true;
      imgEl.removeAttribute("src");
      imgEl.src = "";
    }
  }

  $effect(() => {
    const currentToken = token;
    if (lastToken && lastToken !== currentToken) {
      imageGen += 1;
      clearPendingRetryAndRaf();
      abortingLoad = false;
      loaded = false;
      failed = false;
      retryCount = 0;
      autoAttempts = 0;
      knownAspect = null;
      lockedPriority = loadMode === "preload" ? "prefetch" : "high";
    }
    lastToken = currentToken;
  });

  const effectiveShouldLoad = $derived(
    loadMode === "unload" ? false : shouldLoad || loadMode === "high" || loadMode === "preload"
  );

  // Controlled preload window & memory release when far outside viewport.
  $effect(() => {
    const mode = loadMode;
    if (mode === "high" || mode === "preload") {
      abortingLoad = false;
      if (!shouldLoad) {
        lockedPriority = mode === "preload" ? "prefetch" : "high";
      }
      shouldLoad = true;
    } else if (mode === "unload" && shouldLoad) {
      imageGen += 1;
      abortInFlightImage();
      shouldLoad = false;
      loaded = false;
      failed = false;
    }
  });

  // Fallback observer only for `idle` pages very close to viewport.
  $effect(() => {
    if (shouldLoad || loadMode === "unload") return;
    if (!containerEl) return;

    const rootMargin = horizontal ? "0px 420px" : "420px 0px";
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          shouldLoad = true;
          observer.disconnect();
        }
      },
      { rootMargin }
    );

    observer.observe(containerEl);
    return () => observer.disconnect();
  });

  $effect(() => {
    return () => {
      imageGen += 1;
      abortInFlightImage();
    };
  });

  const src = $derived(
    retryCount > 0
      ? imgProxyUrl(token, true, { priority: "high", bust: retryCount })
      : imgProxyUrl(token, false, { priority: lockedPriority })
  );

  const fallbackDimOpacity = $derived(
    dimBrightness < 0.999 ? Number(Math.max(0, Math.min(0.85, 1 - dimBrightness)).toFixed(4)) : 0
  );

  const horizontalBoxStyle = $derived(() => {
    if (!horizontal) return "";
    if (continuousHorizontal) {
      return "width: auto; max-width: calc(100dvw - var(--safe-left) - var(--safe-right));";
    }
    if (groupPageCount <= 1) {
      return "width: 100%; max-width: 100%;";
    }
    const totalGap = Math.max(0, (groupPageCount - 1) * pageGapPx);
    return `max-width: calc((100% - ${totalGap}px) / ${groupPageCount});`;
  });

  const snapStyle = $derived(() => {
    const parts: string[] = [];
    if (snapPage) {
      parts.push("scroll-snap-align: center;");
    }
    if (snapStopAlways) {
      parts.push("scroll-snap-stop: always;");
    }
    return parts.join(" ");
  });

  const placeholderStyle = $derived(() => {
    if (knownAspect && knownAspect > 0.1 && knownAspect < 10) {
      return `aspect-ratio: ${knownAspect}; background-color: rgba(128, 128, 140, 0.08);`;
    }
    return "background-color: rgba(128, 128, 140, 0.10);";
  });

  $effect(() => {
    if (!loaded || (!bubbleZoomEnabled && !translationEnabled) || !imgEl) {
      imgOverlayBox = null;
      return;
    }
    const targetImg = imgEl;
    const syncBox = () => {
      if (!targetImg) return;
      const w = targetImg.offsetWidth;
      const h = targetImg.offsetHeight;
      if (w > 16 && h > 16) {
        imgOverlayBox = {
          left: targetImg.offsetLeft,
          top: targetImg.offsetTop,
          width: w,
          height: h,
        };
      }
    };
    syncBox();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(syncBox);
    ro.observe(targetImg);
    if (containerEl) ro.observe(containerEl);
    return () => ro.disconnect();
  });

  function handleLoad(e: Event) {
    const img = e.currentTarget as HTMLImageElement | null;
    if (!effectiveShouldLoad || !img || img.getAttribute("src") !== src) {
      return;
    }
    if (img.naturalWidth === 0) {
      handleError(e);
      return;
    }
    const gen = imageGen;
    abortingLoad = false;
    if (img.naturalWidth > 0 && img.naturalHeight > 0) {
      knownAspect = Number((img.naturalWidth / img.naturalHeight).toFixed(4));
      onImageLoaded?.({
        index,
        width: img.naturalWidth,
        height: img.naturalHeight,
      });
    }
    loaded = true;
    failed = false;
    if (bubbleZoomEnabled || translationEnabled) {
      if (overlayRaf !== null) {
        window.cancelAnimationFrame(overlayRaf);
      }
      overlayRaf = window.requestAnimationFrame(() => {
        overlayRaf = null;
        if (gen !== imageGen || !loaded) return;
        if (img.offsetWidth > 16 && img.offsetHeight > 16) {
          imgOverlayBox = {
            left: img.offsetLeft,
            top: img.offsetTop,
            width: img.offsetWidth,
            height: img.offsetHeight,
          };
        }
      });
    }
  }

  function handleError(e?: Event) {
    if (abortingLoad || !effectiveShouldLoad) {
      abortingLoad = false;
      return;
    }
    const img = e?.currentTarget as HTMLImageElement | null;
    if (img && img.getAttribute("src") !== src) {
      return;
    }
    if (autoAttempts < BACKOFF_DELAYS_MS.length) {
      const delay = BACKOFF_DELAYS_MS[autoAttempts];
      const gen = imageGen;
      autoAttempts += 1;
      loaded = false;
      clearPendingRetryAndRaf();
      retryTimer = window.setTimeout(() => {
        retryTimer = null;
        if (gen !== imageGen || !effectiveShouldLoad) return;
        retryCount += 1;
      }, delay);
      return;
    }
    failed = true;
  }

  function retry(e?: MouseEvent) {
    e?.stopPropagation();
    clearPendingRetryAndRaf();
    abortingLoad = false;
    failed = false;
    loaded = false;
    autoAttempts = 0;
    retryCount += 1;
  }
</script>

<div
  bind:this={containerEl}
  data-page-key={pageKey}
  data-page-idx={index}
  data-page-token={token}
  class={horizontal
    ? "relative flex h-full shrink-0 items-center justify-center"
    : "relative flex w-full justify-center"}
  style="{horizontalBoxStyle()} {snapStyle()}"
>
  {#if failed}
    {#if skipBroken}
      <div
        in:viewReveal|local={{ duration: 150, y: 4 }}
        class="my-1 flex items-center justify-center gap-2 rounded-lg border px-3 py-1.5 text-[11px]"
        style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text-muted);"
      >
        <AlertCircle size={13} />
        <span>{settingsStore.t.failedPageSkipped(index + 1)}</span>
        <button
          type="button"
          onclick={retry}
          class="gpu-press inline-flex items-center gap-1 rounded px-1.5 py-0.5 font-medium"
          style="background-color: var(--accent-soft); color: var(--accent);"
        >
          <RotateCcw size={11} />
          {settingsStore.t.retry}
        </button>
      </div>
    {:else}
      <div
        in:viewReveal|local={{ duration: 150, y: 4 }}
        class="flex flex-col items-center justify-center gap-3 rounded-lg border px-4 py-8 text-center {horizontal
          ? 'h-[72dvh] w-[62dvw] max-w-[420px]'
          : 'min-h-[240px] w-full'}"
        style="background-color: var(--surface); border-color: var(--border);"
      >
        <AlertCircle size={22} style="color: var(--danger);" />
        <span class="text-xs" style="color: var(--text-muted);">
          {settingsStore.t.failedPage(index + 1)}
        </span>
        <button
          type="button"
          onclick={retry}
          class="gpu-press inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-medium"
          style="background-color: var(--accent); color: var(--accent-fg);"
        >
          <RotateCcw size={13} />
          {settingsStore.t.retry}
        </button>
      </div>
    {/if}
  {:else if effectiveShouldLoad}
    {#if !loaded}
      <div
        class="flex flex-col items-center justify-center gap-2 text-[11px] {horizontal
          ? 'h-full max-h-full aspect-[5/7] max-w-full rounded'
          : 'aspect-[5/7] w-full'}"
        style="{placeholderStyle()} color: var(--text-muted);"
      >
        <LatticeLoader
          size="md"
          label={autoAttempts > 0
            ? settingsStore.t.retryingPage(index + 1, autoAttempts)
            : settingsStore.t.pageAlt(index + 1)}
        />
      </div>
    {/if}
    <img
      bind:this={imgEl}
      {src}
      alt={settingsStore.t.pageAlt(index + 1)}
      crossorigin="anonymous"
      draggable="false"
      decoding={loadMode === "high" || loaded ? "sync" : "async"}
      fetchpriority={loadMode === "high" ? "high" : "auto"}
      onload={handleLoad}
      onerror={handleError}
      style="backface-visibility: hidden; -webkit-touch-callout: none; -webkit-user-select: none;"
      class={horizontal
        ? "block max-h-full w-auto max-w-full object-contain select-none"
        : "block h-auto w-full select-none"}
      class:hidden={!loaded}
      class:img-reveal={loaded}
    />
    {#if loaded && (bubbleZoomEnabled || translationEnabled) && imgOverlayBox && imgOverlayBox.width > 16}
      <div
        class="pointer-events-none absolute z-20"
        style="left: {imgOverlayBox.left}px; top: {imgOverlayBox.top}px; width: {imgOverlayBox.width}px; height: {imgOverlayBox.height}px;"
      >
        <ReaderAiOverlay
          pageToken={token}
          overlayWidth={imgOverlayBox.width}
          overlayHeight={imgOverlayBox.height}
          {bubbleZoomEnabled}
          {translationEnabled}
          {peekOriginal}
          {activeBubbleKey}
        />
      </div>
    {/if}
  {:else}
    <div
      class={horizontal
        ? "h-full max-h-full aspect-[5/7] max-w-full rounded"
        : "aspect-[5/7] w-full"}
      style={placeholderStyle()}
    ></div>
  {/if}
  {#if !horizontal && (dimEnabled || fallbackDimOpacity > 0.001)}
    <div
      data-page-dim-scrim
      aria-hidden="true"
      class="page-dim-scrim pointer-events-none absolute inset-0 z-10"
      style={dimEnabled ? undefined : `opacity: ${fallbackDimOpacity};`}
    ></div>
  {/if}
</div>

<style>
  .page-dim-scrim {
    background-color: #000000;
    opacity: 0;
  }
</style>
