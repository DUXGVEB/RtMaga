<script lang="ts">
  import { X } from "lucide-svelte";
  import { untrack } from "svelte";
  import { imgProxyUrl } from "../api";
  import { backdropFade, modalDismiss, modalScale, pressable } from "../motion";
  import { bodyPortal } from "../portal";
  import { router } from "../stores/router.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";

  let {
    open,
    coverToken,
    title = "",
    onClose,
  }: {
    open: boolean;
    coverToken: string | null;
    title?: string;
    onClose: () => void;
  } = $props();

  let fullLoaded = $state(false);
  let fullFailed = $state(false);
  let thumbFailed = $state(false);
  let coverAspect = $state<number | null>(null);
  let thumbImgEl = $state<HTMLImageElement | null>(null);
  let fullImgEl = $state<HTMLImageElement | null>(null);
  let activeKey = "";

  const thumbSrc = $derived(coverToken ? imgProxyUrl(coverToken) : "");
  const fullSrc = $derived(coverToken ? imgProxyUrl(coverToken, false, { full: true }) : "");
  const stageStyle = $derived(
    coverAspect !== null && !thumbFailed
      ? `width: min(88vw, calc(78dvh * ${coverAspect.toFixed(6)})); aspect-ratio: ${coverAspect.toFixed(6)}; border-color: var(--glass-border); background-color: var(--surface);`
      : "border-color: var(--glass-border); background-color: var(--surface);"
  );

  $effect(() => {
    const isOpen = open;
    const tok = coverToken;
    const nextKey = isOpen && tok ? tok : "";
    if (nextKey === activeKey) return;
    activeKey = nextKey;
    fullFailed = false;
    thumbFailed = false;
    coverAspect = null;
    fullLoaded = false;

    if (!nextKey) return;

    untrack(() => {
      if (thumbImgEl && thumbImgEl.complete && thumbImgEl.naturalWidth > 0 && thumbImgEl.naturalHeight > 0) {
        coverAspect = thumbImgEl.naturalWidth / thumbImgEl.naturalHeight;
      }
      if (fullImgEl && fullImgEl.complete && fullImgEl.naturalWidth > 0 && fullImgEl.naturalHeight > 0) {
        coverAspect = fullImgEl.naturalWidth / fullImgEl.naturalHeight;
        fullLoaded = true;
      }
    });
  });

  function handleThumbLoad() {
    if (
      coverAspect === null &&
      thumbImgEl &&
      thumbImgEl.naturalWidth > 0 &&
      thumbImgEl.naturalHeight > 0
    ) {
      coverAspect = thumbImgEl.naturalWidth / thumbImgEl.naturalHeight;
    }
  }

  async function handleFullLoad(expectedSrc: string) {
    const img = fullImgEl;
    if (img && typeof img.decode === "function") {
      await img.decode().catch(() => {});
    }
    if (!open || expectedSrc !== fullSrc) return;
    if (img && img.naturalWidth > 0 && img.naturalHeight > 0) {
      coverAspect = img.naturalWidth / img.naturalHeight;
    }
    fullLoaded = true;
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
</script>{#if open && coverToken}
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
      <div class="relative overflow-hidden rounded-[22px] border" style={stageStyle}>
        {#if !thumbFailed}
          <img
            bind:this={thumbImgEl}
            src={thumbSrc}
            alt={title}
            decoding="sync"
            onload={handleThumbLoad}
            onerror={() => {
              thumbFailed = true;
            }}
            class={coverAspect !== null
              ? "block h-full w-full object-contain"
              : "block max-h-[78dvh] max-w-[88vw] object-contain"}
          />
        {/if}
        {#if !fullFailed}
          <img
            bind:this={fullImgEl}
            src={fullSrc}
            alt={title}
            decoding="async"
            onload={() => void handleFullLoad(fullSrc)}
            onerror={() => {
              fullFailed = true;
            }}
            class={thumbFailed
              ? "block max-h-[78dvh] max-w-[88vw] object-contain"
              : `absolute inset-0 h-full w-full object-contain transition-opacity duration-150 ${fullLoaded ? "opacity-100" : "pointer-events-none opacity-0"}`}
          />
        {/if}
        {#if !fullLoaded && !fullFailed}
          <div class="glass-surface absolute right-3 bottom-3 flex h-8 w-8 items-center justify-center rounded-full">
            <LatticeLoader size="xs" />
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
