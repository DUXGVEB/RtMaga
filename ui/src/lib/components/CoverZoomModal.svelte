<script lang="ts">
  import { X } from "lucide-svelte";
  import { imgProxyUrl } from "../api";
  import { backdropFade, modalScale, pressable } from "../motion";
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

  $effect(() => {
    void coverToken;
    fullLoaded = false;
  });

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
</script>

{#if open && coverToken}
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
      transition:modalScale|local
      class="relative z-10 flex max-h-[88dvh] max-w-[92vw] flex-col items-center gap-3"
    >
      <div class="relative overflow-hidden rounded-[22px] border" style="border-color: var(--glass-border); background-color: var(--surface);">
        <img
          src={imgProxyUrl(coverToken)}
          alt={title}
          class="max-h-[78dvh] max-w-[88vw] object-contain {fullLoaded ? 'hidden' : 'block'}"
        />
        <img
          src={imgProxyUrl(coverToken)}
          alt={title}
          onload={() => {
            fullLoaded = true;
          }}
          class="max-h-[78dvh] max-w-[88vw] object-contain {fullLoaded ? 'block' : 'hidden'}"
        />
        {#if !fullLoaded}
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
