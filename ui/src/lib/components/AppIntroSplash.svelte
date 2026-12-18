<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import MinimalistBookLogo from "./MinimalistBookLogo.svelte";

  let { onComplete }: { onComplete: () => void } = $props();

  // ~1.0s single close-then-open cycle (close significantly faster than open).
  const T_HOLD_OPEN = 0.08;
  const T_CLOSE = 0.3;
  const T_HOLD_VANISHED = 0.06;
  const T_OPEN = 0.56;
  const T_INTRO_TOTAL = T_HOLD_OPEN + T_CLOSE + T_HOLD_VANISHED + T_OPEN;

  const FLIGHT_DURATION_MS = 420;
  const BACKDROP_FADE_MS = 320;
  const IOS_EASE = "cubic-bezier(0.32, 0.72, 0, 1)";
  const SPLASH_SIZE = 200;

  let backdropEl = $state<HTMLDivElement | null>(null);
  let flyerEl = $state<HTMLDivElement | null>(null);
  let bookProgress = $state(0);
  let bookFloatY = $state(0);
  let showShadow = $state(true);
  let flying = $state(false);

  let rafId: number | null = null;
  let watchdogTimer: number | null = null;
  let activeAnims: Animation[] = [];
  let finished = false;

  function easeInOutQuart(t: number): number {
    return t < 0.5 ? 8 * t * t * t * t : 1 - Math.pow(-2 * t + 2, 4) / 2;
  }

  function easeOutBackSoft(t: number): number {
    const c1 = 1.15;
    const c3 = c1 + 1;
    return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
  }

  function cleanup() {
    if (rafId !== null && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
    if (watchdogTimer !== null) {
      window.clearTimeout(watchdogTimer);
      watchdogTimer = null;
    }
    for (const anim of activeAnims) {
      try {
        anim.cancel();
      } catch {
        // Ignore already finished animations.
      }
    }
    activeAnims = [];
  }

  function finishIntro() {
    if (finished) return;
    finished = true;
    cleanup();
    onComplete();
  }

  function startFlightToHeader() {
    if (finished) return;
    flying = true;
    bookProgress = 0;
    bookFloatY = 0;
    showShadow = false;

    const flyer = flyerEl;
    const backdrop = backdropEl;
    const target = document.querySelector<HTMLElement>('[data-app-logo-book="true"]');

    if (!flyer || typeof flyer.animate !== "function") {
      finishIntro();
      return;
    }

    const startRect = flyer.getBoundingClientRect();
    const targetRect = target ? target.getBoundingClientRect() : null;

    if (backdrop && typeof backdrop.animate === "function") {
      const fadeAnim = backdrop.animate([{ opacity: 1 }, { opacity: 0 }], {
        duration: BACKDROP_FADE_MS,
        easing: IOS_EASE,
        fill: "forwards",
      });
      activeAnims.push(fadeAnim);
    }

    if (targetRect && targetRect.width >= 12 && targetRect.height >= 12 && startRect.width > 0) {
      const dx = targetRect.left + targetRect.width * 0.5 - (startRect.left + startRect.width * 0.5);
      const dy = targetRect.top + targetRect.height * 0.5 - (startRect.top + startRect.height * 0.5);
      const scale = targetRect.width / startRect.width;

      flyer.style.willChange = "transform";
      const flightAnim = flyer.animate(
        [
          { transform: "translate3d(0px, 0px, 0) scale(1)" },
          {
            transform: `translate3d(${dx.toFixed(2)}px, ${dy.toFixed(2)}px, 0) scale(${scale.toFixed(4)})`,
          },
        ],
        {
          duration: FLIGHT_DURATION_MS,
          easing: IOS_EASE,
          fill: "forwards",
        }
      );
      activeAnims.push(flightAnim);
      void flightAnim.finished.then(finishIntro, finishIntro);
      return;
    }

    // Fallback when AppHeader is hidden (e.g. cold deep-link directly into Reader).
    const fallbackAnim = flyer.animate(
      [
        { opacity: 1, transform: "scale(1)" },
        { opacity: 0, transform: "scale(0.86)" },
      ],
      {
        duration: 260,
        easing: IOS_EASE,
        fill: "forwards",
      }
    );
    activeAnims.push(fallbackAnim);
    void fallbackAnim.finished.then(finishIntro, finishIntro);
  }

  onMount(() => {
    // Hard safety watchdog so intro never stalls if WebView pauses mid-flight.
    watchdogTimer = window.setTimeout(finishIntro, 2400);

    if (typeof requestAnimationFrame !== "function") {
      finishIntro();
      return;
    }

    const startTime = performance.now();

    const step = (now: number) => {
      rafId = null;
      if (finished) return;

      const elapsed = Math.max(0, (now - startTime) / 1000);
      if (elapsed >= T_INTRO_TOTAL) {
        startFlightToHeader();
        return;
      }

      if (elapsed < T_HOLD_OPEN) {
        bookProgress = 0;
      } else if (elapsed < T_HOLD_OPEN + T_CLOSE) {
        const t = (elapsed - T_HOLD_OPEN) / T_CLOSE;
        bookProgress = easeInOutQuart(t);
      } else if (elapsed < T_HOLD_OPEN + T_CLOSE + T_HOLD_VANISHED) {
        bookProgress = 1;
      } else {
        const t = (elapsed - (T_HOLD_OPEN + T_CLOSE + T_HOLD_VANISHED)) / T_OPEN;
        bookProgress = 1 - easeOutBackSoft(t);
      }

      // Dampen breathing float smoothly to 0 right before flight takeoff.
      const tailDamp = Math.max(0, Math.min(1, (T_INTRO_TOTAL - elapsed) / 0.16));
      bookFloatY = Math.sin(elapsed * 3.2) * 3.2 * tailDamp;

      rafId = requestAnimationFrame(step);
    };

    rafId = requestAnimationFrame(step);
  });

  onDestroy(() => {
    cleanup();
  });
</script>

<div
  class="intro-splash-root fixed inset-0 z-[90] flex items-center justify-center overflow-hidden"
  class:pointer-events-none={flying}
  aria-hidden="true"
>
  <div
    bind:this={backdropEl}
    class="intro-splash-backdrop fixed inset-0"
  ></div>

  <div
    bind:this={flyerEl}
    class="relative z-10 flex items-center justify-center"
    style="width: {SPLASH_SIZE}px; height: {SPLASH_SIZE}px;"
  >
    <MinimalistBookLogo
      size={SPLASH_SIZE}
      progress={bookProgress}
      floatY={bookFloatY}
      {showShadow}
    />
  </div>
</div>

<style>
  .intro-splash-backdrop {
    background-color: var(--bg);
    transition: background-color 450ms cubic-bezier(0.32, 0.72, 0, 1);
  }
</style>
