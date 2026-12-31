<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";
  import { backdropFade, glassSheet, glassSheetOut } from "../motion";
  import { bodyPortal } from "../portal";
  import {
    clamp,
    registerSpringDriver,
    Spring,
    SPRING_PHYSICS,
    type SpringDriverHandle,
  } from "../springEngine";
  import { router } from "../stores/router.svelte";

  let {
    open,
    onClose,
    zIndex = 60,
    maxHeight = "90dvh",
    showGrabber = true,
    frosted = false,
    openDuration = 460,
    closeDuration = 320,
    distance = 72,
    children,
  }: {
    open: boolean;
    onClose: () => void;
    zIndex?: number;
    maxHeight?: string;
    showGrabber?: boolean;
    frosted?: boolean;
    openDuration?: number;
    closeDuration?: number;
    distance?: number;
    children: Snippet;
  } = $props();

  let sheetEl = $state<HTMLDivElement | null>(null);
  let backdropEl = $state<HTMLButtonElement | null>(null);

  let activePointerId: number | null = null;
  let dragging = false;
  let startedOnGrabber = false;
  let startX = 0;
  let startY = 0;
  let lastY = 0;
  let lastTime = 0;
  let velocityY = 0;
  let currentDragY = 0;

  const spDragY = new Spring(0);
  let driver: SpringDriverHandle | null = null;
  let dragRenderRaf = 0;

  function cancelPendingDragRender() {
    if (dragRenderRaf !== 0 && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(dragRenderRaf);
      dragRenderRaf = 0;
    }
  }

  function ensureDriver(): SpringDriverHandle {
    if (driver) return driver;
    driver = registerSpringDriver({
      step(fixedDt) {
        spDragY.step(fixedDt, SPRING_PHYSICS.stiffness, SPRING_PHYSICS.bounce);
      },
      render() {
        applySheetTransform(spDragY.x);
      },
      isSettled() {
        return !dragging && spDragY.isSettled(0.2, 1.0);
      },
      onSettle() {
        spDragY.snap(0);
        clearSheetTransform();
      },
    });
    return driver;
  }

  function applySheetTransform(offsetY: number) {
    if (!sheetEl) return;
    const phaseRatio = SPRING_PHYSICS.elasticity / 100;
    let sx = 1;
    let sy = 1;
    if (offsetY < 0) {
      const stretch = clamp((-offsetY / 28) * (phaseRatio * 0.28), 0, 0.045);
      sy = 1 + stretch;
      sx = 1 - stretch * 0.45;
    }
    sheetEl.style.transformOrigin = "center bottom";
    sheetEl.style.transform = `translate3d(0, ${offsetY.toFixed(2)}px, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1)`;
    if (backdropEl) {
      const sheetH = Math.max(240, sheetEl.clientHeight || 360);
      const fade = offsetY > 0 ? clamp(1 - offsetY / (sheetH * 1.15), 0.12, 1) : 1;
      backdropEl.style.opacity = fade.toFixed(3);
    }
  }

  function clearSheetTransform() {
    if (sheetEl) {
      sheetEl.style.transform = "";
      sheetEl.style.willChange = "";
    }
    if (backdropEl) {
      backdropEl.style.opacity = "";
    }
  }

  function isInteractiveExclusion(target: EventTarget | null): boolean {
    if (!(target instanceof Element)) return false;
    return Boolean(
      target.closest('[role="slider"], input, textarea, select, [data-no-sheet-drag], .glass-menu')
    );
  }

  function hasScrolledDescendant(target: EventTarget | null): boolean {
    if (!(target instanceof Element) || !sheetEl) return false;
    let cur: Element | null = target;
    while (cur && cur !== sheetEl) {
      if (cur.scrollTop > 1) return true;
      cur = cur.parentElement;
    }
    return false;
  }

  function onSheetPointerDown(e: PointerEvent) {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    if (isInteractiveExclusion(e.target)) return;
    const onGrabber =
      e.target instanceof Element && Boolean(e.target.closest(".sheet-grabber-zone"));
    if (!onGrabber && hasScrolledDescendant(e.target)) return;

    activePointerId = e.pointerId;
    startedOnGrabber = onGrabber;
    dragging = false;
    startX = e.clientX;
    startY = e.clientY;
    lastY = e.clientY;
    lastTime = performance.now();
    velocityY = 0;
    currentDragY = spDragY.x;
    driver?.sleep();
  }

  function onSheetPointerMove(e: PointerEvent) {
    if (activePointerId !== e.pointerId || !sheetEl) return;
    const dx = e.clientX - startX;
    const dy = e.clientY - startY;

    if (!dragging) {
      const threshold = startedOnGrabber ? 4 : 10;
      if (Math.abs(dx) > 12 && Math.abs(dx) > Math.abs(dy)) {
        activePointerId = null;
        return;
      }
      if (!startedOnGrabber && dy < 0) {
        activePointerId = null;
        return;
      }
      if (Math.abs(dy) < threshold || Math.abs(dy) <= Math.abs(dx) * 1.15) {
        return;
      }
      dragging = true;
      sheetEl.style.willChange = "transform";
      try {
        sheetEl.setPointerCapture(e.pointerId);
      } catch {
      }
    }

    e.preventDefault();
    const now = performance.now();
    const dt = Math.max(0.004, (now - lastTime) / 1000);
    const instantVy = (e.clientY - lastY) / dt;
    velocityY = velocityY * 0.55 + instantVy * 0.45;
    lastY = e.clientY;
    lastTime = now;

    if (dy < 0) {
      currentDragY = -Math.min(26, Math.pow(-dy, 0.72) * 0.9);
    } else {
      currentDragY = dy;
    }
    spDragY.snap(currentDragY);
    if (dragRenderRaf === 0) {
      if (typeof requestAnimationFrame === "function") {
        dragRenderRaf = requestAnimationFrame(() => {
          dragRenderRaf = 0;
          if (dragging) {
            applySheetTransform(currentDragY);
          }
        });
      } else {
        applySheetTransform(currentDragY);
      }
    }
  }

  function endSheetDrag(pointerId: number, cancelled: boolean) {
    if (activePointerId !== pointerId) return;
    cancelPendingDragRender();
    const wasDragging = dragging;
    activePointerId = null;
    dragging = false;
    startedOnGrabber = false;

    if (sheetEl?.hasPointerCapture(pointerId)) {
      try {
        sheetEl.releasePointerCapture(pointerId);
      } catch {
      }
    }

    if (!wasDragging) return;

    const sheetH = Math.max(220, sheetEl?.clientHeight || 360);
    const dismissDist = Math.min(132, sheetH * 0.28);
    const shouldDismiss =
      !cancelled && (currentDragY > dismissDist || (currentDragY > 36 && velocityY > 480));

    if (shouldDismiss) {
      clearSheetTransform();
      spDragY.snap(0);
      onClose();
      return;
    }

    spDragY.x = currentDragY;
    spDragY.v = clamp(velocityY, -1600, 1600);
    spDragY.target = 0;
    ensureDriver().wake();
  }

  $effect(() => {
    if (!open) {
      cancelPendingDragRender();
      activePointerId = null;
      dragging = false;
      currentDragY = 0;
      spDragY.snap(0);
      driver?.sleep();
      return;
    }
    return router.registerBackInterceptor(() => {
      if (open) {
        onClose();
        return true;
      }
      return false;
    });
  });

  onDestroy(() => {
    cancelPendingDragRender();
    driver?.destroy();
    driver = null;
  });
</script>{#if open}
  <div use:bodyPortal={{ zIndex }} class="fixed inset-0 flex items-end justify-center" style="overscroll-behavior: contain;">
    <button
      bind:this={backdropEl}
      type="button"
      aria-label="Close"
      in:backdropFade|local={{ duration: Math.min(400, Math.round(openDuration * 0.7)) }}
      out:backdropFade|local={{ duration: Math.min(340, Math.round(closeDuration * 0.85)) }}
      ontouchmove={(e) => e.preventDefault()}
      onclick={onClose}
      class="modal-backdrop {frosted ? 'modal-backdrop-blur' : ''} fixed inset-0"
      style="touch-action: none;"
    ></button>

    <div
      bind:this={sheetEl}
      role="dialog"
      aria-modal="true"
      tabindex="-1"
      in:glassSheet|local={{ duration: openDuration, distance }}
      out:glassSheetOut|local={{ duration: closeDuration, distance: distance + 12 }}
      onpointerdown={onSheetPointerDown}
      onpointermove={onSheetPointerMove}
      onpointerup={(e) => endSheetDrag(e.pointerId, false)}
      onpointercancel={(e) => endSheetDrag(e.pointerId, true)}
      class="glass-sheet {frosted ? 'glass-sheet-frosted' : ''} relative z-10 flex w-full max-w-lg flex-col overflow-hidden"
      style="max-height: {maxHeight}; padding-bottom: calc(max(14px, var(--safe-bottom)) + var(--ime-bottom)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    >
      {#if showGrabber}
        <div class="sheet-grabber-zone flex w-full shrink-0 justify-center pt-2.5 pb-1.5" style="touch-action: none;">
          <div class="sheet-grabber m-0" aria-hidden="true"></div>
        </div>
      {/if}
      {@render children()}
    </div>
  </div>
{/if}
