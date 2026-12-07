<script lang="ts">
  import { AlertCircle, RotateCcw } from "lucide-svelte";
  import { imgProxyUrl } from "../api";
  import { viewReveal } from "../motion";
  import type { PageLoadMode } from "../readerLayout";
  import { settingsStore } from "../stores/settings.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";

  const BACKOFF_DELAYS_MS = [600, 1500, 3000];

  let {
    token,
    index,
    pageKey = "",
    loadMode = "idle",
    dimEnabled = false,
    dimBrightness = 1,
    snapPage = false,
    snapStopAlways = false,
    skipBroken = false,
    onImageLoaded,
  }: {
    token: string;
    index: number;
    pageKey?: string;
    loadMode?: PageLoadMode;
    dimEnabled?: boolean;
    dimBrightness?: number;
    snapPage?: boolean;
    snapStopAlways?: boolean;
    skipBroken?: boolean;
    onImageLoaded?: (info: { index: number; width: number; height: number }) => void;
  } = $props();

  let containerEl = $state<HTMLDivElement | null>(null);
  let imgEl = $state<HTMLImageElement | null>(null);
  let shouldLoad = $state(false);
  let lockedPriority = $state<"high" | "prefetch">("high");
  let loaded = $state(false);
  let failed = $state(false);
  let retryCount = $state(0);
  let autoAttempts = $state(0);
  let knownAspect = $state<number | null>(null);
  let retryTimer: number | null = null;
  let imageGen = 0;
  let abortingLoad = false;
  let lastToken = "";

  function clearPendingRetryAndRaf() {
    if (retryTimer !== null) {
      window.clearTimeout(retryTimer);
      retryTimer = null;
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

  // Fallback observer only for `preload` pages very close to viewport.
  $effect(() => {
    if (shouldLoad || loadMode !== "preload") return;
    if (!containerEl) return;

    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          shouldLoad = true;
          observer.disconnect();
        }
      },
      { rootMargin: "420px 0px" }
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
  class="relative flex w-full justify-center"
  style={snapStyle()}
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
        class="flex min-h-[240px] w-full flex-col items-center justify-center gap-3 rounded-lg border px-4 py-8 text-center"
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
        class="aspect-[5/7] flex w-full flex-col items-center justify-center gap-2 text-[11px]"
        style="{placeholderStyle()} color: var(--text-muted);"
      >
        {#if loadMode === "high"}
          <LatticeLoader
            size="md"
            label={autoAttempts > 0
              ? settingsStore.t.retryingPage(index + 1, autoAttempts)
              : settingsStore.t.pageAlt(index + 1)}
          />
        {/if}
      </div>
    {/if}
    <img
      bind:this={imgEl}
      {src}
      alt={settingsStore.t.pageAlt(index + 1)}
      crossorigin="anonymous"
      draggable="false"
      decoding="async"
      loading={loadMode === "high" ? "eager" : "lazy"}
      fetchpriority={loadMode === "high" ? "high" : "auto"}
      onload={handleLoad}
      onerror={handleError}
      style="backface-visibility: hidden; -webkit-touch-callout: none; -webkit-user-select: none;"
      class="block h-auto w-full select-none"
      class:hidden={!loaded}
      class:img-reveal={loaded}
    />
  {:else}
    <div
      class="aspect-[5/7] w-full"
      style={placeholderStyle()}
    ></div>
  {/if}
  {#if dimEnabled || fallbackDimOpacity > 0.001}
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
