import type { ActionReturn } from "svelte/action";

let activeScrollLocks = 0;
let lockedScrollEl: HTMLElement | null = null;
let prevMainOverflowY: string | null = null;
let prevMainPaddingRight: string | null = null;

function resolveActiveScrollContainer(): HTMLElement | null {
  return (
    document.querySelector<HTMLElement>('[data-active-scroll-pane="true"]') ??
    document.querySelector<HTMLElement>("main.main-scroll-area")
  );
}

function acquireBodyScrollLock(): void {
  if (typeof document === "undefined") return;
  activeScrollLocks += 1;
  if (activeScrollLocks === 1) {
    const main = resolveActiveScrollContainer();
    if (main) {
      lockedScrollEl = main;
      const scrollbarW = Math.max(0, main.offsetWidth - main.clientWidth);
      prevMainOverflowY = main.style.overflowY;
      prevMainPaddingRight = main.style.paddingRight;
      if (scrollbarW > 0) {
        const basePadRight = Number.parseFloat(getComputedStyle(main).paddingRight) || 0;
        main.style.paddingRight = `${basePadRight + scrollbarW}px`;
      }
      main.style.overflowY = "hidden";
    }
  }
}

function releaseBodyScrollLock(): void {
  if (typeof document === "undefined" || activeScrollLocks <= 0) return;
  activeScrollLocks -= 1;
  if (activeScrollLocks === 0) {
    const main = lockedScrollEl ?? resolveActiveScrollContainer();
    lockedScrollEl = null;
    if (main) {
      if (prevMainOverflowY !== null) {
        main.style.overflowY = prevMainOverflowY;
        prevMainOverflowY = null;
      }
      if (prevMainPaddingRight !== null) {
        main.style.paddingRight = prevMainPaddingRight;
        prevMainPaddingRight = null;
      }
    }
  }
}

export interface BodyPortalOptions {
  /** Stacking tier above header (`z-20`), bottom nav (`z-20`), and floating controls (`z-30`). */
  zIndex?: number;
  /** Whether to lock underlying `<main>` scroll while mounted (defaults to `true`). */
  lockScroll?: boolean;
}

/**
 * Svelte 5 action that portals a modal overlay node directly under `document.body` with an
 * isolated stacking context (`isolation: isolate`) and explicit `z-index` above app chrome.
 */
export function bodyPortal(
  node: HTMLElement,
  options: BodyPortalOptions = {}
): ActionReturn<BodyPortalOptions | undefined> {
  let lockScroll = options.lockScroll ?? true;

  const applyLayer = (opts: BodyPortalOptions) => {
    node.style.isolation = "isolate";
    node.style.zIndex = String(opts.zIndex ?? 65);
  };

  if (typeof document !== "undefined" && document.body) {
    applyLayer(options);
    document.body.appendChild(node);
    if (lockScroll) {
      acquireBodyScrollLock();
    }
  }

  return {
    update(next?: BodyPortalOptions) {
      const nextLock = next?.lockScroll ?? true;
      if (nextLock !== lockScroll) {
        if (nextLock) acquireBodyScrollLock();
        else releaseBodyScrollLock();
        lockScroll = nextLock;
      }
      applyLayer(next ?? {});
    },
    destroy() {
      if (lockScroll) {
        releaseBodyScrollLock();
        lockScroll = false;
      }
      if (node.parentNode) {
        node.parentNode.removeChild(node);
      }
    },
  };
}
