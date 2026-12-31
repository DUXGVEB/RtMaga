<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { imgProxyUrl } from "../api";
  import {
    buildSpringKeyframes,
    easeSpringOpen,
    MOTION_DURATION,
    MOTION_EASING,
    prefersReducedMotion,
    SPRING_OPEN_DURATION_MS,
  } from "../motion";
  import { heroTransitionStore, type HeroFlightState } from "../stores/heroTransition.svelte";

  let ghostEl = $state<HTMLDivElement | null>(null);
  let activeAnim: Animation | null = null;
  let searchRaf: number | null = null;
  let handoffRaf1: number | null = null;
  let handoffRaf2: number | null = null;
  let handledFlightId = -1;

  function cancelActiveMotion() {
    if (searchRaf !== null) {
      cancelAnimationFrame(searchRaf);
      searchRaf = null;
    }
    if (handoffRaf1 !== null) {
      cancelAnimationFrame(handoffRaf1);
      handoffRaf1 = null;
    }
    if (handoffRaf2 !== null) {
      cancelAnimationFrame(handoffRaf2);
      handoffRaf2 = null;
    }
    if (activeAnim) {
      try {
        activeAnim.cancel();
      } catch {
      }
      activeAnim = null;
    }
    if (ghostEl) {
      ghostEl.style.willChange = "";
    }
  }

  function finishWithHandoff(flightId: number, targetEl: HTMLElement | null) {
    heroTransitionStore.markDone(flightId);
    if (typeof requestAnimationFrame !== "function") {
      heroTransitionStore.finish(flightId);
      return;
    }
    let frames = 0;
    const waitPaint = () => {
      handoffRaf1 = null;
      frames += 1;
      const img = targetEl?.querySelector("img") ?? null;
      const imgReady = !img || (img.complete && img.naturalWidth > 0);
      if ((frames >= 1 && imgReady) || frames >= 4) {
        handoffRaf2 = requestAnimationFrame(() => {
          handoffRaf2 = null;
          if (ghostEl) ghostEl.style.willChange = "";
          heroTransitionStore.finish(flightId);
        });
        return;
      }
      handoffRaf1 = requestAnimationFrame(waitPaint);
    };
    handoffRaf1 = requestAnimationFrame(waitPaint);
  }

  function settledRect(el: HTMLElement): DOMRect {
    let left = 0;
    let top = 0;
    let width = 0;
    let height = 0;
    const rect = el.getBoundingClientRect();
    left = rect.left;
    top = rect.top;
    width = rect.width;
    height = rect.height;

    let cursor: HTMLElement | null = el.closest<HTMLElement>("[data-route-shell]");
    let hops = 0;
    while (cursor && hops < 3) {
      const tf = window.getComputedStyle(cursor).transform;
      if (tf && tf !== "none") {
        try {
          const m = new DOMMatrixReadOnly(tf);
          const sx = Math.abs(m.a) > 0.05 ? m.a : 1;
          const sy = Math.abs(m.d) > 0.05 ? m.d : 1;
          left -= m.m41;
          top -= m.m42;
          width /= sx;
          height /= sy;
        } catch {
        }
      }
      cursor = cursor.parentElement?.closest<HTMLElement>("[data-route-shell]") ?? null;
      hops += 1;
    }
    return new DOMRect(left, top, width, height);
  }

  function startFlight(flight: HeroFlightState, node: HTMLDivElement) {
    if (prefersReducedMotion() || typeof node.animate !== "function") {
      heroTransitionStore.finish(flight.id);
      return;
    }

    const selector = `[data-hero-cover-target="manga-${flight.mangaId}"]`;
    const startedAt = performance.now();
    const MAX_TARGET_WAIT_MS = 180;
    const MIN_ATTEMPTS = 6;
    let attempts = 0;

    node.style.willChange = "transform, opacity";

    const locateAndFly = () => {
      searchRaf = null;
      if (heroTransitionStore.active?.id !== flight.id) return;

      const target = document.querySelector<HTMLElement>(selector);
      const targetRect = target ? settledRect(target) : null;

      if (target && targetRect && targetRect.width >= 12 && targetRect.height >= 12) {
        heroTransitionStore.markFlying(flight.id);

        const targetRadius = window.getComputedStyle(target).borderRadius || "12px";
        const dx = flight.from.left - targetRect.left;
        const dy = flight.from.top - targetRect.top;
        const sx = Math.max(0.1, flight.from.width / targetRect.width);
        const sy = Math.max(0.1, flight.from.height / targetRect.height);
        const travelPx = Math.hypot(dx, dy);
        const flightDuration = Math.round(
          Math.max(
            SPRING_OPEN_DURATION_MS,
            Math.min(460, MOTION_DURATION.heroFlight + Math.max(0, travelPx - 360) * 0.04)
          )
        );

        node.style.left = `${targetRect.left.toFixed(2)}px`;
        node.style.top = `${targetRect.top.toFixed(2)}px`;
        node.style.width = `${targetRect.width.toFixed(2)}px`;
        node.style.height = `${targetRect.height.toFixed(2)}px`;
        node.style.borderRadius = targetRadius;
        node.style.transformOrigin = "top left";

        const frames = buildSpringKeyframes(
          32,
          (p) => {
            const u = 1 - p;
            const curX = dx * u;
            const curY = dy * u;
            const curSx = sx + (1 - sx) * p;
            const curSy = sy + (1 - sy) * p;
            return {
              transform: `translate3d(${curX.toFixed(2)}px, ${curY.toFixed(2)}px, 0) scale(${curSx.toFixed(4)}, ${curSy.toFixed(4)})`,
              opacity: 1,
            };
          },
          easeSpringOpen
        );

        const anim = node.animate(frames, {
          duration: flightDuration,
          easing: "linear",
          fill: "forwards",
        });

        activeAnim = anim;
        let handedOff = false;
        const done = () => {
          if (handedOff) return;
          handedOff = true;
          if (activeAnim === anim) activeAnim = null;
          finishWithHandoff(flight.id, target);
        };
        anim.onfinish = done;
        anim.oncancel = () => {
          if (handedOff) return;
          handedOff = true;
          if (activeAnim === anim) activeAnim = null;
          node.style.willChange = "";
          heroTransitionStore.finish(flight.id);
        };
        return;
      }

      attempts += 1;
      if (attempts < MIN_ATTEMPTS || performance.now() - startedAt < MAX_TARGET_WAIT_MS) {
        searchRaf = requestAnimationFrame(locateAndFly);
        return;
      }

      const fadeAnim = node.animate(
        [
          { opacity: 1, transform: "scale(1)" },
          { opacity: 0, transform: "scale(0.96)" },
        ],
        { duration: 90, easing: MOTION_EASING.snappyCss, fill: "forwards" }
      );
      activeAnim = fadeAnim;
      const done = () => {
        if (activeAnim === fadeAnim) activeAnim = null;
        node.style.willChange = "";
        heroTransitionStore.finish(flight.id);
      };
      fadeAnim.onfinish = done;
      fadeAnim.oncancel = done;
    };

    void tick().then(() => {
      if (heroTransitionStore.active?.id !== flight.id) return;
      locateAndFly();
    });
  }

  $effect(() => {
    const flight = heroTransitionStore.active;
    const node = ghostEl;
    if (!flight || !node) {
      cancelActiveMotion();
      if (!flight) handledFlightId = -1;
      return;
    }
    if (flight.id === handledFlightId) return;
    handledFlightId = flight.id;
    cancelActiveMotion();
    startFlight(flight, node);
  });

  onDestroy(() => {
    cancelActiveMotion();
  });
</script>{#if heroTransitionStore.active}
  {@const flight = heroTransitionStore.active}
  <div class="hero-flight-layer" aria-hidden="true">
    <div
      bind:this={ghostEl}
      class="hero-flight-card"
      style="left: {flight.from.left}px; top: {flight.from.top}px; width: {flight.from.width}px; height: {flight.from.height}px; border-radius: {flight.from.borderRadius};"
    >
      <img
        src={imgProxyUrl(flight.coverToken)}
        alt=""
        decoding="sync"
        draggable="false"
        class="h-full w-full object-cover"
      />
    </div>
  </div>
{/if}
<style>
  .hero-flight-layer {
    position: fixed;
    inset: 0;
    z-index: 55;
    pointer-events: none;
    overflow: hidden;
  }

  .hero-flight-card {
    position: fixed;
    overflow: hidden;
    contain: layout style paint;
    background-color: var(--surface-subtle);
    border: 1px solid var(--border);
    box-shadow: var(--shadow-md);
  }
</style>
