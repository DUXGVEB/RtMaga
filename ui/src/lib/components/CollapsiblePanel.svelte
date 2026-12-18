<script lang="ts">
  import { onDestroy, untrack, type Snippet } from "svelte";

  interface Props {
    open: boolean;
    id?: string;
    class?: string;
    contentClass?: string;
    contentStyle?: string;
    children: Snippet;
  }

  let {
    open,
    id,
    class: className = "",
    contentClass = "",
    contentStyle = "",
    children,
  }: Props = $props();

  let closing = $state(false);
  let expanded = $state(false);
  let gridEl = $state<HTMLDivElement | null>(null);
  const shouldRender = $derived(open || closing);

  let didInit = false;
  let raf1: number | null = null;
  let raf2: number | null = null;
  let closeTimer: number | null = null;

  function clearTimers() {
    if (raf1 !== null && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(raf1);
      raf1 = null;
    }
    if (raf2 !== null && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(raf2);
      raf2 = null;
    }
    if (closeTimer !== null) {
      window.clearTimeout(closeTimer);
      closeTimer = null;
    }
  }

  function finishClose() {
    clearTimers();
    closing = false;
    expanded = false;
  }

  function onTransitionEnd(e: TransitionEvent) {
    if (e.target !== gridEl || e.propertyName !== "grid-template-rows") return;
    if (!open && closing) {
      finishClose();
    }
  }

  $effect(() => {
    const isOpen = open;
    untrack(() => {
      if (!didInit) {
        didInit = true;
        expanded = isOpen;
        closing = false;
        return;
      }

      clearTimers();

      if (isOpen) {
        closing = false;
        expanded = false;
        if (typeof requestAnimationFrame === "function") {
          raf1 = requestAnimationFrame(() => {
            raf1 = null;
            void gridEl?.offsetHeight;
            raf2 = requestAnimationFrame(() => {
              raf2 = null;
              if (open) {
                expanded = true;
              }
            });
          });
        } else {
          expanded = true;
        }
      } else if (expanded || closing) {
        closing = true;
        expanded = false;
        closeTimer = window.setTimeout(() => {
          closeTimer = null;
          if (!open) {
            finishClose();
          }
        }, 340);
      } else {
        closing = false;
        expanded = false;
      }
    });
  });

  onDestroy(() => {
    clearTimers();
  });
</script>

{#if shouldRender}
  <div
    bind:this={gridEl}
    {id}
    class="collapsible-panel {className}"
    data-expanded={expanded ? "true" : "false"}
    ontransitionend={onTransitionEnd}
  >
    <div
      class="collapsible-panel-inner {contentClass}"
      style={contentStyle}
      inert={!open}
    >
      {@render children()}
    </div>
  </div>
{/if}

<style>
  .collapsible-panel {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 300ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .collapsible-panel[data-expanded="true"] {
    grid-template-rows: 1fr;
  }

  .collapsible-panel-inner {
    min-height: 0;
    overflow: hidden;
    opacity: 0;
    transform: translate3d(0, -6px, 0) scale(0.985);
    transform-origin: top center;
    transition:
      opacity 220ms ease,
      transform 340ms var(--ease-spring);
  }

  .collapsible-panel[data-expanded="true"] > .collapsible-panel-inner {
    opacity: 1;
    transform: translate3d(0, 0, 0) scale(1);
  }
</style>
