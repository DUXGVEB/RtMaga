<script lang="ts">
  import { X } from "lucide-svelte";
  import { imgProxyUrl } from "../api";
  import { backdropFade, modalScale, pressable } from "../motion";
  import { bodyPortal } from "../portal";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";

  let {
    open = false,
    coverToken = null,
    title = "",
    onClose,
  }: {
    open: boolean;
    coverToken?: string | null;
    title?: string;
    onClose: () => void;
  } = $props();

  const t = $derived(settingsStore.t);
  let fullImgEl = $state<HTMLImageElement | null>(null);
  let fullLoaded = $state(false);
  let fullFailed = $state(false);
  let thumbFailed = $state(false);

  $effect(() => {
    const isOpen = open;
    const tok = coverToken;
    if (isOpen && tok) {
      thumbFailed = false;
      fullFailed = false;
      fullLoaded = Boolean(fullImgEl && fullImgEl.complete && fullImgEl.naturalWidth > 0);
    }
  });

  $effect(() => {
    if (!open || !coverToken) return;
    const unregisterBack = router.registerBackInterceptor(() => {
      if (open) {
        onClose();
        return true;
      }
      return false;
    });
    return () => {
      unregisterBack();
    };
  });
</script>

{#if open && coverToken}
  <div
    use:bodyPortal={{ zIndex: 65 }}
    class="fixed inset-0 z-[65] isolate flex items-center justify-center p-4 sm:p-8"
    style="padding-top: max(1rem, var(--safe-top)); padding-bottom: max(1rem, var(--safe-bottom)); padding-left: max(1rem, var(--safe-left)); padding-right: max(1rem, var(--safe-right));"
    role="dialog"
    aria-modal="true"
    aria-label={t.viewOriginalCover}
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local={{ duration: 180 }}
      onclick={onClose}
      class="fixed inset-0 bg-black/88"
    ></div>

    <button
      type="button"
      transition:backdropFade|local={{ duration: 180 }}
      use:pressable
      onclick={onClose}
      aria-label={t.cancel}
      class="fixed top-4 right-4 z-20 inline-flex h-10 w-10 items-center justify-center rounded-full border border-white/15 bg-black/75 text-white transition-colors hover:bg-black/90"
      style="top: max(1rem, var(--safe-top)); right: max(1rem, var(--safe-right));"
    >
      <X size={18} />
    </button>

    <div
      transition:modalScale|local={{ duration: 180, start: 0.94, y: 8 }}
      class="relative z-10 flex max-h-[88dvh] max-w-[92vw] items-center justify-center"
      style="transform-origin: center center;"
    >
      {#if !thumbFailed}
        <img
          src={imgProxyUrl(coverToken)}
          alt={title}
          onerror={() => {
            thumbFailed = true;
          }}
          class="max-h-[88dvh] max-w-[92vw] rounded-2xl object-contain shadow-2xl"
        />
      {/if}
      {#if !fullFailed}
        <img
          bind:this={fullImgEl}
          src={imgProxyUrl(coverToken, false, { full: true })}
          alt={title}
          onload={() => {
            fullLoaded = true;
          }}
          onerror={() => {
            fullFailed = true;
          }}
          class="{thumbFailed ? 'relative' : 'absolute inset-0 m-auto'} max-h-[88dvh] max-w-[92vw] rounded-2xl object-contain shadow-2xl transition-opacity duration-200 {fullLoaded
            ? 'opacity-100'
            : 'opacity-0'}"
        />
      {/if}
      {#if !fullLoaded && !fullFailed}
        <div
          class="pointer-events-none absolute bottom-3 left-1/2 -translate-x-1/2 inline-flex items-center gap-2 rounded-full border border-white/15 bg-black/70 px-3 py-1.5 text-xs font-medium text-white backdrop-blur-md"
        >
          <LatticeLoader size="xs" tone="inherit" inline />
          <span>{t.loadingOriginalCover}</span>
        </div>
      {/if}
    </div>
  </div>
{/if}
