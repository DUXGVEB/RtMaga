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
  function handleBackdropClick() {
    if (typeof document !== "undefined" && document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    onClose();
  }
</script>{#if open}
  <div
    use:bodyPortal={{ zIndex }}
    class="fixed inset-0 flex items-center justify-center p-5"
    style="padding-top: calc(20px + var(--safe-top)); padding-bottom: calc(20px + var(--safe-bottom) + var(--ime-bottom)); overscroll-behavior: contain;"
  >
    <button
      type="button"
      aria-label="Close"
      in:backdropFade|local={{ duration: 220 }}
      out:backdropFade|local={{ duration: 160 }}
      ontouchmove={(e) => e.preventDefault()}
      onclick={handleBackdropClick}
      class="modal-backdrop fixed inset-0"
      style="touch-action: none;"
    ></button>

    <div
      role="dialog"
      aria-modal="true"
      in:modalScale|local
      out:modalDismiss|local
      class="dialog-surface relative z-10 flex max-h-full w-full max-w-[340px] flex-col overflow-y-auto rounded-[24px] p-5"
      style="overscroll-behavior: contain;"
    >
      {@render children()}
    </div>
  </div>
{/if}
