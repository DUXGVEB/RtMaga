<script module lang="ts">
  // Module-scoped reactive launch flag: plays once per cold launch across responsive mobile/desktop
  // shells, and never replays when resizing, returning from Reader, or toggling the desktop sidebar.
  let launchIntroPending = $state(true);
  let launchIntroTimer: ReturnType<typeof setTimeout> | null = null;

  function scheduleLaunchComplete() {
    if (!launchIntroPending || launchIntroTimer !== null) return;
    launchIntroTimer = setTimeout(() => {
      launchIntroPending = false;
      launchIntroTimer = null;
    }, 520);
  }

  function finishLaunchIntro() {
    launchIntroPending = false;
    if (launchIntroTimer !== null) {
      clearTimeout(launchIntroTimer);
      launchIntroTimer = null;
    }
  }
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { prefersReducedMotion } from "../motion";
  import {
    BRAND_WORDMARK_DURATION_MS,
    BRAND_WORDMARK_EASING,
    BRAND_WORDMARK_KEYFRAMES,
    shouldReduceSplashMotion,
  } from "../splashTransition";
  import { settingsStore } from "../stores/settings.svelte";
  import { splashTransitionStore } from "../stores/splashTransition.svelte";

  let {
    class: className = "",
    collapsed = false,
  }: {
    class?: string;
    collapsed?: boolean;
  } = $props();

  let textEl = $state<HTMLSpanElement | null>(null);
  let timelineAnim: Animation | null = null;
  let lastCollapsed: boolean | null = null;
  let launchTimelineStarted = false;

  const reduced = $derived(
    shouldReduceSplashMotion(
      prefersReducedMotion() || Boolean(settingsStore.value.accessibility.reduceMotion)
    )
  );
  const supportsWaapi = $derived(
    typeof HTMLElement !== "undefined" && typeof HTMLElement.prototype.animate === "function"
  );
  const waitingForSplash = $derived(
    launchIntroPending && !reduced && !splashTransitionStore.handoffStarted
  );
  const playLaunch = $derived(
    launchIntroPending && !reduced && splashTransitionStore.handoffStarted && !supportsWaapi
  );

  function ensureTimeline(initialTimeMs: number): Animation | null {
    if (!textEl || typeof textEl.animate !== "function") return null;
    if (!timelineAnim) {
      timelineAnim = textEl.animate([...BRAND_WORDMARK_KEYFRAMES], {
        duration: BRAND_WORDMARK_DURATION_MS,
        easing: BRAND_WORDMARK_EASING,
        fill: "both",
      });
      timelineAnim.pause();
      timelineAnim.currentTime = initialTimeMs;
    }
    return timelineAnim;
  }

  function clearTimeline() {
    if (timelineAnim) {
      try {
        timelineAnim.cancel();
      } catch {
        // Ignore detached animations.
      }
      timelineAnim = null;
    }
  }

  // Run cold-launch emergence on the shared WAAPI timeline when splash handoff starts.
  $effect(() => {
    if (!launchIntroPending) return;
    if (reduced) {
      finishLaunchIntro();
      return;
    }
    if (splashTransitionStore.handoffStarted && !launchTimelineStarted) {
      launchTimelineStarted = true;
      scheduleLaunchComplete();
      const anim = ensureTimeline(0);
      if (anim) {
        anim.playbackRate = 1;
        anim.onfinish = () => {
          finishLaunchIntro();
        };
        anim.play();
      }
    }
  });

  // Cyclically retract (reverse) and expand (forward) on the exact same launch timeline.
  $effect(() => {
    const targetCollapsed = collapsed;
    const isReduced = reduced;
    const el = textEl;
    if (!el) return;

    if (lastCollapsed === null) {
      lastCollapsed = targetCollapsed;
      if (targetCollapsed) {
        clearTimeline();
        el.style.opacity = "0";
        el.style.transform = "translate3d(calc(-100% - 0.625rem), 0, 0)";
      }
      return;
    }

    if (targetCollapsed === lastCollapsed) return;
    lastCollapsed = targetCollapsed;

    if (launchIntroPending) {
      finishLaunchIntro();
    }

    if (isReduced) {
      clearTimeline();
      el.style.opacity = targetCollapsed ? "0" : "1";
      el.style.transform = targetCollapsed
        ? "translate3d(calc(-100% - 0.625rem), 0, 0)"
        : "translate3d(0, 0, 0)";
      return;
    }

    el.style.opacity = "";
    el.style.transform = "";
    const anim = ensureTimeline(targetCollapsed ? BRAND_WORDMARK_DURATION_MS : 0);
    if (!anim) {
      el.style.opacity = targetCollapsed ? "0" : "1";
      el.style.transform = targetCollapsed
        ? "translate3d(calc(-100% - 0.625rem), 0, 0)"
        : "translate3d(0, 0, 0)";
      return;
    }

    anim.onfinish = null;
    anim.playbackRate = targetCollapsed ? -1 : 1;
    anim.play();
  });

  onDestroy(() => {
    clearTimeline();
    if (launchIntroPending && splashTransitionStore.handoffStarted) {
      finishLaunchIntro();
    }
  });
</script>

<div
  class="brand-wordmark-mask flex min-w-0 max-w-full items-center {className}"
  aria-hidden={collapsed}
>
  <span
    bind:this={textEl}
    class="block truncate text-sm font-bold tracking-tight"
    class:brand-wordmark-waiting={waitingForSplash}
    class:brand-wordmark-launch={playLaunch}
    onanimationend={finishLaunchIntro}
  >
    RtMaga
  </span>
</div>
