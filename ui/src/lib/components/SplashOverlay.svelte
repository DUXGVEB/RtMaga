<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { prefersReducedMotion } from "../motion";
  import {
    computeSplashFlipGeometry,
    createSplashReadyGate,
    formatSplashFlightTransform,
    resolveSplashExitStrategy,
    selectVisibleTargetRect,
    shouldReduceSplashMotion,
    SPLASH_EASING,
    SPLASH_TIMING,
    type SplashReadyHandle,
  } from "../splashTransition";
  import { splashTransitionStore } from "../stores/splashTransition.svelte";
  import RtMagaLogo from "./RtMagaLogo.svelte";

  let {
    readyPromise,
  }: {
    readyPromise: Promise<unknown>;
  } = $props();

  let overlayEl = $state<HTMLDivElement | null>(null);
  let backdropEl = $state<HTMLDivElement | null>(null);
  let logoEl = $state<HTMLDivElement | null>(null);
  let exiting = $state(false);

  let completed = false;
  let exitStarted = false;
  let readyGate: SplashReadyHandle | null = null;
  const timers: ReturnType<typeof setTimeout>[] = [];
  const rafIds: number[] = [];
  const activeAnimations: Animation[] = [];
  const promotedNodes = new Set<HTMLElement>();

  function scheduleTimer(fn: () => void, ms: number): void {
    const id = setTimeout(() => {
      const idx = timers.indexOf(id);
      if (idx >= 0) timers.splice(idx, 1);
      fn();
    }, ms);
    timers.push(id);
  }

  function scheduleRaf(fn: () => void): void {
    if (typeof requestAnimationFrame !== "function") {
      fn();
      return;
    }
    const id = requestAnimationFrame(() => {
      const idx = rafIds.indexOf(id);
      if (idx >= 0) rafIds.splice(idx, 1);
      fn();
    });
    rafIds.push(id);
  }

  function waitForLayoutSettle(fn: () => void): void {
    // Wait two animation frames so responsive breakpoints, safe-area insets,
    // theme tokens, and initial layout bounds have painted cleanly before measurement.
    scheduleRaf(() => {
      if (completed) return;
      scheduleRaf(() => {
        if (completed) return;
        fn();
      });
    });
  }

  function promote(node: HTMLElement | null, value: string): void {
    if (!node) return;
    node.style.willChange = value;
    promotedNodes.add(node);
  }

  function trackAnim(anim: Animation): Animation {
    activeAnimations.push(anim);
    return anim;
  }

  function findVisibleLogoTarget(): { el: HTMLElement; rect: DOMRect } | null {
    if (typeof document === "undefined" || typeof window === "undefined") return null;
    const nodes = document.querySelectorAll<HTMLElement>("[data-splash-logo-target]");
    const candidates = Array.from(nodes).map((el) => {
      const style = window.getComputedStyle(el);
      const hidden =
        !el.isConnected ||
        style.display === "none" ||
        style.visibility === "hidden" ||
        style.visibility === "collapse";
      return {
        el,
        rect: el.getBoundingClientRect(),
        hidden,
      };
    });
    const match = selectVisibleTargetRect(candidates, window.innerWidth, window.innerHeight);
    if (!match) return null;
    return { el: match.el, rect: match.rect as DOMRect };
  }

  function collectVisibleRevealTargets(): HTMLElement[] {
    if (typeof document === "undefined") return [];
    const nodes = document.querySelectorAll<HTMLElement>("[data-splash-reveal]");
    const visible: HTMLElement[] = [];
    for (const el of nodes) {
      if (!el.isConnected) continue;
      const rect = el.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        visible.push(el);
      }
    }
    return visible;
  }

  function finishAndCleanup(): void {
    if (completed) return;
    completed = true;

    readyGate?.cancel();
    readyGate = null;

    while (timers.length > 0) {
      const id = timers.pop();
      if (id !== undefined) clearTimeout(id);
    }

    if (typeof cancelAnimationFrame === "function") {
      while (rafIds.length > 0) {
        const id = rafIds.pop();
        if (id !== undefined) cancelAnimationFrame(id);
      }
    } else {
      rafIds.length = 0;
    }

    // Mark store done BEFORE cancelling WAAPI fill-forwards animations so CSS opacity
    // on header logo and primary UI is already 1 with zero single-frame flicker.
    splashTransitionStore.finish();

    for (const anim of activeAnimations) {
      anim.onfinish = null;
      anim.oncancel = null;
      try {
        anim.cancel();
      } catch {
        // Ignore already-finished or detached animations.
      }
    }
    activeAnimations.length = 0;

    for (const node of promotedNodes) {
      node.style.willChange = "";
    }
    promotedNodes.clear();
  }

  function runExit(): void {
    if (completed || exitStarted) return;
    exitStarted = true;
    exiting = true;

    // Immediately unblock pointer interaction with underlying UI as exit begins.
    if (overlayEl) {
      overlayEl.style.pointerEvents = "none";
    }

    try {
      const reduceMotion = shouldReduceSplashMotion(prefersReducedMotion());
      const supportsWaapi = Boolean(overlayEl && typeof overlayEl.animate === "function");

      let targetMatch: { el: HTMLElement; rect: DOMRect } | null = null;
      let geometry = null;
      if (!reduceMotion && supportsWaapi && logoEl) {
        const splashRect = logoEl.getBoundingClientRect();
        targetMatch = findVisibleLogoTarget();
        geometry = targetMatch
          ? computeSplashFlipGeometry(splashRect, targetMatch.rect)
          : null;
      }

      const strategy = resolveSplashExitStrategy({
        reduceMotion,
        supportsWaapi,
        geometry,
      });

      if (strategy === "reduced") {
        // Bypass flight transform; reveal header logo & UI immediately and dismiss cleanly (<=150ms).
        splashTransitionStore.markExiting();
        splashTransitionStore.markHandoff();
        if (!supportsWaapi || !overlayEl) {
          finishAndCleanup();
          return;
        }
        promote(overlayEl, "opacity");
        const fade = trackAnim(
          overlayEl.animate([{ opacity: 1 }, { opacity: 0 }], {
            duration: SPLASH_TIMING.reducedFadeMs,
            easing: SPLASH_EASING.backdrop,
            fill: "forwards",
          })
        );
        fade.onfinish = finishAndCleanup;
        fade.oncancel = finishAndCleanup;
        scheduleTimer(
          finishAndCleanup,
          SPLASH_TIMING.reducedFadeMs + SPLASH_TIMING.watchdogSlackMs
        );
        return;
      }

      if (strategy === "fallback" || !targetMatch || !geometry || !logoEl || !backdropEl) {
        // Missing target or zero-dimension rect (e.g. cold deep-link to Reader): graceful overlay fade-out.
        const revealNodes = supportsWaapi ? collectVisibleRevealTargets() : [];
        for (const node of revealNodes) {
          promote(node, "opacity");
          trackAnim(
            node.animate([{ opacity: 0 }, { opacity: 1 }], {
              duration: SPLASH_TIMING.fallbackFadeMs,
              easing: SPLASH_EASING.backdrop,
              fill: "both",
            })
          );
        }
        splashTransitionStore.markExiting();
        splashTransitionStore.markHandoff();
        if (!supportsWaapi || !overlayEl) {
          finishAndCleanup();
          return;
        }
        promote(overlayEl, "opacity");
        const fade = trackAnim(
          overlayEl.animate([{ opacity: 1 }, { opacity: 0 }], {
            duration: SPLASH_TIMING.fallbackFadeMs,
            easing: SPLASH_EASING.backdrop,
            fill: "forwards",
          })
        );
        fade.onfinish = finishAndCleanup;
        fade.oncancel = finishAndCleanup;
        scheduleTimer(
          finishAndCleanup,
          SPLASH_TIMING.fallbackFadeMs + SPLASH_TIMING.watchdogSlackMs
        );
        return;
      }

      // Full GPU-composited FLIP shared-element flight (transform + opacity only).
      const targetEl = targetMatch.el;
      const revealNodes = collectVisibleRevealTargets();

      promote(logoEl, "transform, opacity");
      promote(backdropEl, "opacity");
      promote(targetEl, "opacity");
      for (const node of revealNodes) {
        promote(node, "opacity");
      }

      // 1. Centered splash logo flies to measured top-left header logo slot.
      const flightAnim = trackAnim(
        logoEl.animate(
          [
            { transform: "translate3d(0px, 0px, 0) scale(1)" },
            { transform: formatSplashFlightTransform(geometry) },
          ],
          {
            duration: SPLASH_TIMING.flightDurationMs,
            easing: SPLASH_EASING.flight,
            fill: "forwards",
          }
        )
      );

      // 2. Backdrop dissolves shortly after flight begins to expose underlying app UI.
      trackAnim(
        backdropEl.animate([{ opacity: 1 }, { opacity: 0 }], {
          delay: SPLASH_TIMING.backdropDelayMs,
          duration: SPLASH_TIMING.backdropDurationMs,
          easing: SPLASH_EASING.backdrop,
          fill: "forwards",
        })
      );

      // 3. Subtle opacity fade-in on primary content & header controls synced with backdrop fade.
      for (const node of revealNodes) {
        trackAnim(
          node.animate([{ opacity: 0 }, { opacity: 1 }], {
            delay: SPLASH_TIMING.backdropDelayMs,
            duration: SPLASH_TIMING.uiRevealDurationMs,
            easing: SPLASH_EASING.backdrop,
            fill: "both",
          })
        );
      }

      // 4. Final 165ms crossfade handoff: splash logo (1 -> 0) into real header logo (0 -> 1).
      trackAnim(
        logoEl.animate([{ opacity: 1 }, { opacity: 0 }], {
          delay: SPLASH_TIMING.handoffDelayMs,
          duration: SPLASH_TIMING.handoffDurationMs,
          easing: SPLASH_EASING.handoffOut,
          fill: "both",
        })
      );

      trackAnim(
        targetEl.animate([{ opacity: 0 }, { opacity: 1 }], {
          delay: SPLASH_TIMING.handoffDelayMs,
          duration: SPLASH_TIMING.handoffDurationMs,
          easing: SPLASH_EASING.handoffIn,
          fill: "both",
        })
      );

      // Trigger header wordmark emergence right as the logo enters its handoff settle window.
      scheduleTimer(() => {
        if (!completed) {
          splashTransitionStore.markHandoff();
        }
      }, SPLASH_TIMING.handoffDelayMs);

      // Flip phase to "exiting" AFTER WAAPI fill-both animations are attached so targets stay seamless.
      splashTransitionStore.markExiting();

      flightAnim.onfinish = finishAndCleanup;
      flightAnim.oncancel = finishAndCleanup;
      scheduleTimer(
        finishAndCleanup,
        SPLASH_TIMING.flightDurationMs + SPLASH_TIMING.watchdogSlackMs
      );
    } catch {
      finishAndCleanup();
    }
  }

  onMount(() => {
    if (!splashTransitionStore.active) {
      completed = true;
      return;
    }

    // Absolute hard failsafe ceiling in case timers/animations stall in a backgrounded WebView.
    scheduleTimer(
      finishAndCleanup,
      SPLASH_TIMING.failsafeTimeoutMs + SPLASH_TIMING.flightDurationMs + SPLASH_TIMING.watchdogSlackMs
    );

    readyGate = createSplashReadyGate({
      readyPromise,
      minHoldMs: SPLASH_TIMING.minHoldMs,
      failsafeTimeoutMs: SPLASH_TIMING.failsafeTimeoutMs,
      shouldSkipHold: () => shouldReduceSplashMotion(prefersReducedMotion()),
    });

    void readyGate.promise.then((res) => {
      if (completed || res.cancelled) return;
      waitForLayoutSettle(() => {
        runExit();
      });
    });
  });

  onDestroy(() => {
    finishAndCleanup();
  });
</script>

<div
  bind:this={overlayEl}
  class="splash-overlay"
  class:splash-exiting={exiting}
  aria-hidden="true"
>
  <div bind:this={backdropEl} class="splash-backdrop"></div>
  <div class="splash-stage">
    <div bind:this={logoEl} class="splash-logo-anchor">
      <RtMagaLogo size={SPLASH_TIMING.initialLogoSizePx} flat class="block" />
    </div>
  </div>
</div>

<style>
  .splash-overlay {
    position: fixed;
    inset: 0;
    z-index: 120;
    overflow: hidden;
    user-select: none;
    touch-action: none;
  }

  .splash-overlay.splash-exiting {
    pointer-events: none;
  }

  .splash-backdrop {
    position: absolute;
    inset: 0;
    background-color: var(--bg);
  }

  .splash-stage {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  .splash-logo-anchor {
    width: 96px;
    height: 96px;
    display: flex;
    align-items: center;
    justify-content: center;
    transform-origin: 50% 50%;
    contain: layout style;
  }
</style>
