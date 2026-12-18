<script lang="ts">
  import { onDestroy } from "svelte";
  import { imgProxyUrl } from "../api";
  import {
    buildSpringKeyframes,
    easeSpringOpen,
    MOTION_DURATION,
    MOTION_EASING,
    SPRING_OPEN_DURATION_MS,
  } from "../motion";
  import { heroTransitionStore, type HeroFlightState } from "../stores/heroTransition.svelte";

  let ghostEl = $state<HTMLDivElement | null>(null);
  let activeAnim: Animation | null = null;
  let searchRaf: number | null = null;
  let handledFlightId = -1;

  function cancelActiveMotion() {
    if (searchRaf !== null) {
      cancelAnimationFrame(searchRaf);
      searchRaf = null;
    }
    if (activeAnim) {
      try {
        activeAnim.cancel();
      } catch {
        // Ignore already finished animations.
      }
      activeAnim = null;
    }
    if (ghostEl) {
      ghostEl.style.willChange = "";
    }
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

    // Strip transforms from route transition shells (inner pane + optional outer chrome layer)
    // without walking unrelated nodes on every rAF tick.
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
          // Ignore unsupported transform matrices.
        }
      }
      cursor = cursor.parentElement?.closest<HTMLElement>("[data-route-shell]") ?? null;
      hops += 1;
    }
    return new DOMRect(left, top, width, height);
  }

  function startFlight(flight: HeroFlightState, node: HTMLDivElement) {
    if (typeof node.animate !== "function") {
      heroTransitionStore.finish(flight.id);
      return;
    }

    const selector = `[data-hero-cover-target="manga-${flight.mangaId}"]`;
    // Bounded target-discovery window (180ms max) so missing targets on error or redirect
    // never leave a ~0.5s stalled ghost cover on screen.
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
        // Sample exact 240Hz spring curve (Bounce 0.62, Stiffness 340) into WAAPI keyframes.
        const flightDuration = Math.round(
          Math.max(
            SPRING_OPEN_DURATION_MS,
            Math.min(460, MOTION_DURATION.heroFlight + Math.max(0, travelPx - 360) * 0.04)
          )
        );

        // Lock layout box to exact destination rect and animate ONLY GPU-composited transform + opacity.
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
        const done = () => {
          if (activeAnim === anim) activeAnim = null;
          node.style.willChange = "";
          heroTransitionStore.finish(flight.id);
        };
        anim.onfinish = done;
        anim.oncancel = done;
        return;
      }

      attempts += 1;
      if (attempts < MIN_ATTEMPTS || performance.now() - startedAt < MAX_TARGET_WAIT_MS) {
        searchRaf = requestAnimationFrame(locateAndFly);
        return;
      }

      // Target did not mount in time (e.g. navigation aborted or error state): fade out cleanly.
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

    searchRaf = requestAnimationFrame(locateAndFly);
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
</script>

{#if heroTransitionStore.active}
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
