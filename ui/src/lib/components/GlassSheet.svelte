<script lang="ts">
  import type { Snippet } from "svelte";
  import { backdropFade, glassSheet } from "../motion";
  import { bodyPortal } from "../portal";
  import { router } from "../stores/router.svelte";

  let {
    open,
    onClose,
    zIndex = 60,
    maxHeight = "90dvh",
    showGrabber = true,
    children,
  }: {
    open: boolean;
    onClose: () => void;
    zIndex?: number;
    maxHeight?: string;
    showGrabber?: boolean;
    children: Snippet;
  } = $props();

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

{#if open}
  <div use:bodyPortal={{ zIndex }} class="fixed inset-0 flex items-end justify-center">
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
      transition:glassSheet|local
      class="glass-sheet relative z-10 flex w-full max-w-lg flex-col overflow-hidden"
      style="max-height: {maxHeight}; padding-bottom: max(14px, var(--safe-bottom)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    >
      {#if showGrabber}
        <div class="sheet-grabber" aria-hidden="true"></div>
      {/if}
      {@render children()}
    </div>
  </div>
{/if}
