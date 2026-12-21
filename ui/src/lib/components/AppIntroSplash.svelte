<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { prefersReducedMotion } from "../motion";
  import MinimalistBookLogo from "./MinimalistBookLogo.svelte";

  let {
    onComplete,
    bootReady,
  }: {
    onComplete: () => void;
    bootReady?: Promise<void>;
  } = $props();

  const T_HOLD_OPEN = 0.08;
  const T_CLOSE = 0.3;
  const T_HOLD_VANISHED = 0.06;
  const T_OPEN = 0.56;
  const T_INTRO_TOTAL = T_HOLD_OPEN + T_CLOSE + T_HOLD_VANISHED + T_OPEN;

  const MAX_FRAME_DT = 1 / 30;
  const BOOT_WAIT_CAP_MS = 220;
  const WARMUP_MIN_FRAMES = 3;
  const WARMUP_MAX_FRAMES = 8;
  const FLIGHT_DURATION_MS = 420;
  const BACKDROP_FADE_MS = 320;
  const IOS_EASE = "cubic-bezier(0.32, 0.72, 0, 1)";
  const SPLASH_SIZE = 200;

  let backdropEl = $state<HTMLDivElement | null>(null);
  let flyerEl = $state<HTMLDivElement | null>(null);
  let logoRef = $state<{
    setFrame: (p: number, verticalFloat?: number, shadowVisible?: boolean) => void;
  } | null>(null);
  let flying = $state(false);

  let rafId: number | null = null;
  let watchdogTimer: number | null = null;
  let bootCapTimer: number | null = null;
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
    if (bootCapTimer !== null) {
      window.clearTimeout(bootCapTimer);
      bootCapTimer = null;
    }
    for (const anim of activeAnims) {
      try {
        anim.cancel();
      } catch {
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
    logoRef?.setFrame(0, 0, false);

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

  function startReducedMotionFade() {
    if (finished) return;
    flying = true;
    const backdrop = backdropEl;
    const flyer = flyerEl;
    if (backdrop && typeof backdrop.animate === "function") {
      const a = backdrop.animate([{ opacity: 1 }, { opacity: 0 }], {
        duration: 140,
        easing: "ease-out",
        fill: "forwards",
      });
      activeAnims.push(a);
    }
    if (flyer && typeof flyer.animate === "function") {
      const a = flyer.animate([{ opacity: 1 }, { opacity: 0 }], {
        duration: 140,
        easing: "ease-out",
        fill: "forwards",
      });
      activeAnims.push(a);
      void a.finished.then(finishIntro, finishIntro);
      return;
    }
    finishIntro();
  }

  onMount(() => {
    watchdogTimer = window.setTimeout(finishIntro, 3600);

    if (typeof requestAnimationFrame !== "function") {
      finishIntro();
      return;
    }

    const beginSequence = () => {
      if (finished) return;
      if (prefersReducedMotion()) {
        startReducedMotionFade();
        return;
      }

      let warmupFrames = 0;
      let lastWarmupNow = 0;
      let elapsed = 0;
      let lastNow = 0;

      const step = (now: number) => {
        rafId = null;
        if (finished) return;

        if (lastNow === 0) {
          lastNow = now;
        } else {
          const dt = Math.min(Math.max((now - lastNow) / 1000, 0), MAX_FRAME_DT);
          lastNow = now;
          elapsed += dt;
        }

        if (elapsed >= T_INTRO_TOTAL) {
          startFlightToHeader();
          return;
        }

        let progress: number;
        if (elapsed < T_HOLD_OPEN) {
          progress = 0;
        } else if (elapsed < T_HOLD_OPEN + T_CLOSE) {
          const t = (elapsed - T_HOLD_OPEN) / T_CLOSE;
          progress = easeInOutQuart(t);
        } else if (elapsed < T_HOLD_OPEN + T_CLOSE + T_HOLD_VANISHED) {
          progress = 1;
        } else {
          const t = (elapsed - (T_HOLD_OPEN + T_CLOSE + T_HOLD_VANISHED)) / T_OPEN;
          progress = 1 - easeOutBackSoft(t);
        }

        const tailDamp = Math.max(0, Math.min(1, (T_INTRO_TOTAL - elapsed) / 0.16));
        const floatY = Math.sin(elapsed * 3.2) * 3.2 * tailDamp;
        logoRef?.setFrame(progress, floatY, true);

        rafId = requestAnimationFrame(step);
      };

      const warmup = (now: number) => {
        rafId = null;
        if (finished) return;
        const deltaMs = lastWarmupNow > 0 ? now - lastWarmupNow : 999;
        lastWarmupNow = now;
        warmupFrames += 1;
        logoRef?.setFrame(0, 0, true);

        const stable = warmupFrames >= WARMUP_MIN_FRAMES && deltaMs < 48;
        if (stable || warmupFrames >= WARMUP_MAX_FRAMES) {
          rafId = requestAnimationFrame(step);
          return;
        }
        rafId = requestAnimationFrame(warmup);
      };

      rafId = requestAnimationFrame(warmup);
    };

    if (bootReady) {
      let started = false;
      const startOnce = () => {
        if (started || finished) return;
        started = true;
        if (bootCapTimer !== null) {
          window.clearTimeout(bootCapTimer);
          bootCapTimer = null;
        }
        beginSequence();
      };
      bootCapTimer = window.setTimeout(startOnce, BOOT_WAIT_CAP_MS);
      void bootReady.finally(startOnce);
    } else {
      beginSequence();
    }
  });

  onDestroy(() => {
    cleanup();
  });

  function skipIntro(e: Event) {
    e.stopPropagation();
    finishIntro();
  }
</script><div
  class="intro-splash-root fixed inset-0 z-[90] flex items-center justify-center overflow-hidden"
  role="presentation"
  onpointerdown={skipIntro}
  onclick={skipIntro}
>
  <div
    bind:this={backdropEl}
    class="intro-splash-backdrop fixed inset-0"
  ></div>

  <div
    bind:this={flyerEl}
    class="intro-splash-flyer relative z-10 flex items-center justify-center"
    style="width: {SPLASH_SIZE}px; height: {SPLASH_SIZE}px;"
  >
    <MinimalistBookLogo
      bind:this={logoRef}
      size={SPLASH_SIZE}
      progress={0}
      floatY={0}
      showShadow
    />
  </div>
</div>
<style>
  .intro-splash-backdrop {
    background-color: var(--bg);
    will-change: opacity;
  }

  .intro-splash-flyer {
    will-change: transform, opacity;
    transform: translate3d(0, 0, 0);
  }
</style>
