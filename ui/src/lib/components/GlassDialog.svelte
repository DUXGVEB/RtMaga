<script lang="ts">
  import type { Snippet } from "svelte";
  import { backdropFade, modalDismiss, modalScale } from "../motion";
  import { bodyPortal } from "../portal";
  import { router } from "../stores/router.svelte";

  let {
    open,
    onClose,
    zIndex = 70,
    children,
  }: {
    open: boolean;
    onClose: () => void;
    zIndex?: number;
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
  <div use:bodyPortal={{ zIndex }} class="fixed inset-0 flex items-center justify-center p-5">
    <button
      type="button"
      aria-label="Close"
      in:backdropFade|local={{ duration: 220 }}
      out:backdropFade|local={{ duration: 160 }}
      onclick={onClose}
      class="modal-backdrop fixed inset-0"
    ></button>

    <div
      role="dialog"
      aria-modal="true"
      in:modalScale|local
      out:modalDismiss|local
      class="dialog-surface relative z-10 flex max-h-[85dvh] w-full max-w-[340px] flex-col overflow-hidden rounded-[24px] p-5"
    >
      {@render children()}
    </div>
  </div>
{/if}
