<script lang="ts">
  import { BookOpen, X } from "lucide-svelte";
  import { untrack } from "svelte";
  import { imgProxyUrl } from "../api";
  import {
    computeZoomImageConstraints,
    computeZoomStageMaxWidthPx,
  } from "../coverPending";
  import { backdropFade, modalDismiss, modalScale, pressable } from "../motion";
  import { bodyPortal } from "../portal";
  import { router } from "../stores/router.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";

  let {
    open,
    coverToken,
    coverPending = false,
    title = "",
    onClose,
  }: {
    open: boolean;
    coverToken: string | null;
    coverPending?: boolean;
    title?: string;
    onClose: () => void;
  } = $props();

  const DEFAULT_COVER_ASPECT = 114 / 162;

  let fullLoaded = $state(false);
  let fullFailed = $state(false);
  let naturalWidth = $state<number | null>(null);
  let naturalHeight = $state<number | null>(null);
  let coverAspect = $state<number | null>(null);
  let fullImgEl = $state<HTMLImageElement | null>(null);
  let blurCanvasEl = $state<HTMLCanvasElement | null>(null);
  let viewportW = $state(typeof window !== "undefined" ? window.innerWidth : 420);
  let viewportH = $state(typeof window !== "undefined" ? window.innerHeight : 880);
  let activeKey = "";

  const fullSrc = $derived(coverToken ? imgProxyUrl(coverToken, false, { full: true }) : "");
  const showPendingLoader = $derived(Boolean(!coverToken && coverPending));
  const effectiveAspect = $derived(coverAspect ?? DEFAULT_COVER_ASPECT);
  const stageMaxWidthPx = $derived(computeZoomStageMaxWidthPx(naturalWidth));
  const isInsetCover = $derived(
    fullLoaded &&
      naturalWidth !== null &&
      naturalWidth < Math.min(viewportW * 0.88, viewportH * 0.78 * effectiveAspect) - 2
  );
  const stageWidthExpr = $derived(
    stageMaxWidthPx !== null
      ? `min(88vw, calc(78dvh * ${effectiveAspect.toFixed(6)}), ${stageMaxWidthPx}px)`
      : `min(88vw, calc(78dvh * ${effectiveAspect.toFixed(6)}))`
  );
  const stageStyle = $derived(
    `width: ${stageWidthExpr}; aspect-ratio: ${effectiveAspect.toFixed(6)}; border-color: var(--glass-border); background-color: ${showPendingLoader || (!fullLoaded && !fullFailed) || isInsetCover ? "#000000" : "var(--surface)"}; color: #ffffff;`
  );
  const sharpImageStyle = $derived(
    naturalWidth !== null && naturalHeight !== null
      ? `max-width: min(100%, ${naturalWidth}px); max-height: min(100%, ${naturalHeight}px);`
      : "max-width: 100%; max-height: 100%;"
  );

  function drawBlurredCopy(img: HTMLImageElement | null, canvas: HTMLCanvasElement | null) {
    if (!img || !canvas || img.naturalWidth <= 0 || img.naturalHeight <= 0) return;
    const targetW = Math.min(256, Math.max(48, img.naturalWidth));
    const targetH = Math.max(48, Math.round((targetW * img.naturalHeight) / img.naturalWidth));
    canvas.width = targetW;
    canvas.height = targetH;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    try {
      ctx.clearRect(0, 0, targetW, targetH);
      ctx.drawImage(img, 0, 0, targetW, targetH);
    } catch {
    }
  }

  $effect(() => {
    const isOpen = open;
    const tok = coverToken;
    const nextKey = isOpen && tok ? tok : "";
    if (nextKey === activeKey) return;
    activeKey = nextKey;
    fullFailed = false;
    fullLoaded = false;
    naturalWidth = null;
    naturalHeight = null;
    coverAspect = null;

    if (!nextKey) return;

    untrack(() => {
      if (typeof window !== "undefined") {
        viewportW = window.innerWidth;
        viewportH = window.innerHeight;
      }
      if (fullImgEl && fullImgEl.complete && fullImgEl.naturalWidth > 0 && fullImgEl.naturalHeight > 0) {
        const dims = computeZoomImageConstraints(fullImgEl.naturalWidth, fullImgEl.naturalHeight);
        if (dims) {
          naturalWidth = dims.maxWidthPx;
          naturalHeight = dims.maxHeightPx;
          coverAspect = dims.aspectRatio;
        }
        fullLoaded = true;
        drawBlurredCopy(fullImgEl, blurCanvasEl);
      }
    });
  });

  $effect(() => {
    if (fullLoaded && fullImgEl && blurCanvasEl) {
      drawBlurredCopy(fullImgEl, blurCanvasEl);
    }
  });

  async function handleFullLoad(expectedSrc: string) {
    const img = fullImgEl;
    if (img && typeof img.decode === "function") {
      await img.decode().catch(() => {});
    }
    if (!open || expectedSrc !== fullSrc) return;
    if (img) {
      const dims = computeZoomImageConstraints(img.naturalWidth, img.naturalHeight);
      if (dims) {
        naturalWidth = dims.maxWidthPx;
        naturalHeight = dims.maxHeightPx;
        coverAspect = dims.aspectRatio;
      }
    }
    fullLoaded = true;
    drawBlurredCopy(img, blurCanvasEl);
  }

  $effect(() => {
    if (!open) return;
    return router.registerBackInterceptor(() => {
      if (open) {
        onClose();
        return true;
      }
      return false;
    });
  });
</script>{#if open && (coverToken || coverPending)}
  <div use:bodyPortal={{ zIndex: 75 }} class="fixed inset-0 flex items-center justify-center p-5">
    <button
      type="button"
      aria-label="Close"
      transition:backdropFade|local
      onclick={onClose}
      class="modal-backdrop fixed inset-0"
    ></button>

    <div
      role="dialog"
      aria-modal="true"
      in:modalScale|local
      out:modalDismiss|local
      class="relative z-10 flex max-h-[88dvh] max-w-[92vw] flex-col items-center gap-3"
    >
      <div
        class="relative flex items-center justify-center overflow-hidden rounded-[22px] border"
        style={stageStyle}
      >
        {#if showPendingLoader}
          <LatticeLoader size="md" tone="inherit" />
        {:else if coverToken && !fullFailed}
          <canvas
            bind:this={blurCanvasEl}
            aria-hidden="true"
            class="pointer-events-none absolute inset-0 h-full w-full scale-110 object-cover blur-2xl transition-opacity duration-150 {fullLoaded
              ? isInsetCover
                ? 'opacity-55'
                : 'opacity-80'
              : 'opacity-0'}"
          ></canvas>
          <img
            bind:this={fullImgEl}
            src={fullSrc}
            alt={title}
            crossorigin="anonymous"
            decoding="async"
            onload={() => void handleFullLoad(fullSrc)}
            onerror={() => {
              fullFailed = true;
            }}
            style={sharpImageStyle}
            class="relative z-10 block h-auto w-auto object-contain transition-opacity duration-150 {isInsetCover
              ? 'rounded-[14px] shadow-[0_12px_28px_rgba(0,0,0,0.48)]'
              : ''} {fullLoaded ? 'opacity-100' : 'pointer-events-none opacity-0'}"
          />
          {#if !fullLoaded}
            <div class="absolute inset-0 z-20 flex items-center justify-center bg-black text-white">
              <LatticeLoader size="md" tone="inherit" />
            </div>
          {/if}
        {:else}
          <div class="flex h-full w-full items-center justify-center" style="color: var(--text-muted);">
            <BookOpen size={36} strokeWidth={1.5} class="opacity-45" />
          </div>
        {/if}
      </div>

      <button
        type="button"
        use:pressable
        onclick={onClose}
        aria-label="Close"
        class="glass-surface press-spring flex h-11 w-11 items-center justify-center rounded-full"
        style="color: var(--text);"
      >
        <X size={20} />
      </button>
    </div>
  </div>
{/if}
