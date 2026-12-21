<script lang="ts">
  import { onDestroy, untrack, type Snippet } from "svelte";
  import { prefersReducedMotion } from "../motion";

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

  let mounted = $state(untrack(() => open));
  let closing = $state(false);
  let expanded = $state(untrack(() => open));
  let gridEl = $state<HTMLDivElement | null>(null);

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
    mounted = false;
  }

  function onTransitionEnd(e: TransitionEvent) {
    if (e.target !== gridEl || e.propertyName !== "grid-template-rows") return;
    if (!open && closing) {
      finishClose();
    }
  }

  $effect.pre(() => {
    const isOpen = open;
    untrack(() => {
      if (!didInit) {
        didInit = true;
        mounted = isOpen;
        expanded = isOpen;
        closing = false;
        return;
      }

      clearTimers();

      if (prefersReducedMotion()) {
        closing = false;
        expanded = isOpen;
        mounted = isOpen;
        return;
      }

      if (isOpen) {
        const wasMounted = mounted;
        mounted = true;
        closing = false;
        if (!wasMounted) {
          expanded = false;
        }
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
      } else if (mounted && (expanded || closing)) {
        closing = true;
        expanded = false;
        closeTimer = window.setTimeout(() => {
          closeTimer = null;
          if (!open) {
            finishClose();
          }
        }, 360);
      } else {
        closing = false;
        expanded = false;
        mounted = false;
      }
    });
  });

  onDestroy(() => {
    clearTimers();
  });
</script>{#if mounted}
  <div
    bind:this={gridEl}
    {id}
    class="collapsible-panel {className}"
    data-expanded={expanded ? "true" : "false"}
    ontransitionend={onTransitionEnd}
  >
    <div class="collapsible-panel-inner" inert={!open}>
      <div class="collapsible-panel-body {contentClass}" style={contentStyle}>
        {@render children()}
      </div>
    </div>
  </div>
{/if}
<style>
  .collapsible-panel {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 280ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .collapsible-panel[data-expanded="true"] {
    grid-template-rows: 1fr;
    transition: grid-template-rows 320ms cubic-bezier(0.25, 1, 0.5, 1);
  }

  .collapsible-panel-inner {
    min-height: 0;
    overflow: hidden;
  }

  .collapsible-panel-body {
    opacity: 0;
    transform: translate3d(0, -4px, 0);
    transition:
      opacity 220ms cubic-bezier(0.4, 0, 0.2, 1),
      transform 280ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .collapsible-panel[data-expanded="true"] > .collapsible-panel-inner > .collapsible-panel-body {
    opacity: 1;
    transform: translate3d(0, 0, 0);
    transition:
      opacity 240ms cubic-bezier(0.25, 1, 0.5, 1),
      transform 320ms cubic-bezier(0.25, 1, 0.5, 1);
  }
</style>
