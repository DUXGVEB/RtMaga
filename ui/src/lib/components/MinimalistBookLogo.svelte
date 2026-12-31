<script lang="ts">
  import { onDestroy, onMount } from "svelte";

  let {
    size = 44,
    hitboxWidth,
    hitboxHeight,
    interactive = false,
    progress = 0,
    floatY = 0,
    showShadow = false,
    hidden = false,
    slotAttr = false,
    ariaLabel = "RtMaga",
  }: {
    size?: number;
    hitboxWidth?: number;
    hitboxHeight?: number;
    interactive?: boolean;

    progress?: number;

    floatY?: number;
    showShadow?: boolean;
    hidden?: boolean;
    slotAttr?: boolean;
    ariaLabel?: string;
  } = $props();

  const uid = `book-logo-${Math.random().toString(36).slice(2, 8)}`;

  const OPEN_SPRING = { stiffness: 170, damping: 16.5 };
  const PRESS_SPRING = { stiffness: 440, damping: 28 };
  const MANUAL_CLOSE_DURATION_SEC = 0.36;

  let book3dEl = $state<HTMLDivElement | null>(null);
  let wingLeftEl = $state<HTMLDivElement | null>(null);
  let wingRightEl = $state<HTMLDivElement | null>(null);
  let shadeLeftEl = $state<SVGRectElement | null>(null);
  let shadeRightEl = $state<SVGRectElement | null>(null);
  let shadowEl = $state<HTMLDivElement | null>(null);

  let isVanishedTarget = $state(false);

  let simP = 0;
  let simPVel = 0;
  let manualClosing = false;
  let manualCloseElapsed = 0;
  let manualCloseStartP = 0;
  let pressPos = 0;
  let pressVel = 0;
  let pressTarget = 0;
  let rafId: number | null = null;
  let lastFrameTime = 0;

  const boxW = $derived(hitboxWidth ?? size);
  const boxH = $derived(hitboxHeight ?? size);
  const perspectivePx = $derived(Math.max(160, Math.round(size * 4.5)));
  const scaleFactor = $derived(size / 200);

  function easeInOutQuart(t: number): number {
    return t < 0.5 ? 8 * t * t * t * t : 1 - Math.pow(-2 * t + 2, 4) / 2;
  }

  function stepSpring(
    pos: number,
    vel: number,
    target: number,
    stiffness: number,
    damping: number,
    dt: number
  ): [number, number] {
    const force = (target - pos) * stiffness;
    const accel = force - vel * damping;
    const nextVel = vel + accel * dt;
    const nextPos = pos + nextVel * dt;
    return [nextPos, nextVel];
  }

  let lastShadeOpacity = -1;

  function renderBook(
    p: number,
    verticalFloat: number,
    pressAmount: number,
    shadowVisible = true
  ) {
    if (!book3dEl || !wingLeftEl || !wingRightEl) return;

    const phase1 = Math.min(1, p / 0.72);
    const wingAngle = phase1 * 90;

    const phase2 = p <= 0.72 ? 0 : Math.min(1, (p - 0.72) / 0.28);
    const vanishEase = phase2 * phase2;

    const baseScale = 1 - Math.max(0, phase1) * 0.08;
    const pressScale = 1 - pressAmount * 0.065;
    const collapseScaleX = Math.max(0, 1 - vanishEase);
    const collapseScaleY = 1 - vanishEase * 0.65;

    const finalScaleX = baseScale * pressScale * collapseScaleX;
    const finalScaleY = baseScale * pressScale * collapseScaleY;

    const opacity = p >= 0.995 ? 0 : Math.max(0, 1 - Math.pow(phase2, 1.35));

    const activeFloat = verticalFloat * Math.max(0, 1 - Math.max(0, phase1) * 0.7);
    const liftY = activeFloat - Math.max(0, phase1) * (7 * scaleFactor);
    const tiltX = Math.max(-3, phase1 * 6);

    book3dEl.style.opacity = opacity.toFixed(4);
    book3dEl.style.transform =
      `translate3d(0, ${liftY.toFixed(2)}px, 0) ` +
      `rotateX(${tiltX.toFixed(2)}deg) ` +
      `scale3d(${finalScaleX.toFixed(4)}, ${finalScaleY.toFixed(4)}, 1)`;

    wingLeftEl.style.transform = `rotateY(${wingAngle.toFixed(2)}deg)`;
    wingRightEl.style.transform = `rotateY(${(-wingAngle).toFixed(2)}deg)`;

    const shadeOpacity = Math.max(0, Math.min(0.85, Math.max(0, phase1) * 0.75));
    if (Math.abs(shadeOpacity - lastShadeOpacity) >= 0.004) {
      lastShadeOpacity = shadeOpacity;
      const shadeStr = shadeOpacity.toFixed(3);
      if (shadeLeftEl) shadeLeftEl.style.opacity = shadeStr;
      if (shadeRightEl) shadeRightEl.style.opacity = shadeStr;
    }

    if (shadowEl) {
      if (!shadowVisible) {
        shadowEl.style.opacity = "0";
      } else {
        const shadowScaleX = Math.max(0, (1 - Math.max(0, phase1) * 0.55) * (1 - vanishEase));
        const shadowScaleY = Math.max(0, (1 - Math.max(0, phase1) * 0.25) * (1 - vanishEase * 0.7));
        const shadowOpacity =
          opacity * Math.max(0, 0.78 - Math.max(0, phase1) * 0.35 - activeFloat * 0.015);
        shadowEl.style.transform = `scale3d(${shadowScaleX.toFixed(3)}, ${shadowScaleY.toFixed(3)}, 1)`;
        shadowEl.style.opacity = shadowOpacity.toFixed(4);
      }
    }
  }

  export function setFrame(p: number, verticalFloat = 0, shadowVisible = true) {
    renderBook(p, verticalFloat, 0, shadowVisible);
  }

  function stopLoop() {
    if (rafId !== null && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
  }

  function isInteractiveSettled(): boolean {
    const pressSettled =
      Math.abs(pressPos - pressTarget) < 0.001 && Math.abs(pressVel) < 0.005;
    if (manualClosing) return false;
    if (isVanishedTarget) {
      return simP >= 0.999 && pressSettled;
    }
    return Math.abs(simP) < 0.0008 && Math.abs(simPVel) < 0.004 && pressSettled;
  }

  function tickInteractive(now: number) {
    rafId = null;
    const dt = Math.min(Math.max((now - lastFrameTime) / 1000, 0), 0.05);
    lastFrameTime = now;
    const subStep = 1 / 120;
    let remaining = dt;
    let guard = 0;
    while (remaining > 1e-5 && guard < 12) {
      const h = Math.min(subStep, remaining);
      remaining -= h;
      guard += 1;
      [pressPos, pressVel] = stepSpring(
        pressPos,
        pressVel,
        pressTarget,
        PRESS_SPRING.stiffness,
        PRESS_SPRING.damping,
        h
      );

      if (manualClosing) {
        manualCloseElapsed += h;
        const t = Math.min(1, manualCloseElapsed / MANUAL_CLOSE_DURATION_SEC);
        simP = manualCloseStartP + (1 - manualCloseStartP) * easeInOutQuart(t);
        if (t >= 1) {
          simP = 1;
          manualClosing = false;
        }
      } else if (!isVanishedTarget) {
        [simP, simPVel] = stepSpring(
          simP,
          simPVel,
          0,
          OPEN_SPRING.stiffness,
          OPEN_SPRING.damping,
          h
        );
      }
    }

    renderBook(simP, 0, pressPos);

    if (isInteractiveSettled()) {
      simP = isVanishedTarget ? 1 : 0;
      simPVel = 0;
      pressPos = pressTarget;
      pressVel = 0;
      renderBook(simP, 0, pressPos);
      return;
    }

    if (typeof requestAnimationFrame === "function") {
      rafId = requestAnimationFrame(tickInteractive);
    }
  }

  function wakeInteractive() {
    if (!interactive) return;
    if (typeof requestAnimationFrame !== "function") {
      simP = isVanishedTarget ? 1 : 0;
      renderBook(simP, 0, 0);
      return;
    }
    if (rafId === null) {
      lastFrameTime = performance.now();
      rafId = requestAnimationFrame(tickInteractive);
    }
  }

  function toggleFold(e?: MouseEvent | KeyboardEvent) {
    e?.stopPropagation();
    if (!interactive) return;
    isVanishedTarget = !isVanishedTarget;
    if (isVanishedTarget) {
      manualClosing = true;
      manualCloseElapsed = 0;
      manualCloseStartP = Math.max(0, Math.min(1, simP));
      simPVel = 0;
    } else {
      manualClosing = false;
      simPVel = -0.35;
    }
    wakeInteractive();
  }

  function onPointerDown(e: PointerEvent) {
    if (!interactive) return;
    e.stopPropagation();
    if (simP < 0.65) {
      pressTarget = 1;
      wakeInteractive();
    }
  }

  function releasePress() {
    if (!interactive) return;
    if (pressTarget !== 0) {
      pressTarget = 0;
      wakeInteractive();
    }
  }

  $effect(() => {
    if (interactive) return;
    renderBook(progress, floatY, 0);
  });

  onMount(() => {
    renderBook(interactive ? simP : progress, interactive ? 0 : floatY, 0);
  });

  onDestroy(() => {
    stopLoop();
  });
</script>{#snippet bookAssembly()}
  <div
    bind:this={book3dEl}
    data-app-logo-book={slotAttr ? "true" : undefined}
    class="book-3d"
    style="width: {size}px; height: {size}px;"
  >
    <div bind:this={wingLeftEl} class="book-wing book-wing-left">
      <svg viewBox="0 0 100 200" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
        <defs>
          <clipPath id="{uid}-clip-left">
            <path d="M 36,56 C 36,44 44,40 53,46 L 100,84 L 100,154 C 82,140 60,130 36,126 Z" />
          </clipPath>
          <linearGradient id="{uid}-shade-left" x1="1" y1="0.5" x2="0" y2="0.5">
            <stop offset="0%" stop-color="#000000" stop-opacity="0.52" />
            <stop offset="55%" stop-color="#000000" stop-opacity="0.14" />
            <stop offset="100%" stop-color="#ffffff" stop-opacity="0.1" />
          </linearGradient>
        </defs>
        <path
          class="book-svg-primary"
          d="M 36,56 C 36,44 44,40 53,46 L 100,84 L 100,154 C 82,140 60,130 36,126 Z"
        />
        <rect
          bind:this={shadeLeftEl}
          x="0"
          y="0"
          width="100"
          height="200"
          fill="url(#{uid}-shade-left)"
          clip-path="url(#{uid}-clip-left)"
          opacity="0"
        />
      </svg>
    </div>

    <div bind:this={wingRightEl} class="book-wing book-wing-right">
      <svg viewBox="100 0 100 200" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
        <defs>
          <clipPath id="{uid}-clip-right">
            <path d="M 100,84 L 147,46 C 156,40 164,44 164,56 L 164,126 C 140,130 118,140 100,154 Z" />
          </clipPath>
          <mask id="{uid}-cutout-mask">
            <rect x="100" y="0" width="100" height="200" fill="#ffffff" />
            <path
              d="M 100,154 L 100,104 L 154,70 L 154,121 C 134,125 116,136 100,154 Z"
              fill="#000000"
            />
          </mask>
          <mask id="{uid}-shade-mask">
            <rect x="100" y="0" width="100" height="200" fill="#ffffff" />
            <path
              d="M 100,154 L 100,104 L 154,70 L 154,121 C 134,125 116,136 100,154 Z"
              fill="#000000"
            />
            <path
              d="M 106,150 C 122,136 138,127 158,123 L 158,127 C 138,131 122,141 106,154 Z"
              fill="#ffffff"
            />
            <path
              d="M 107,108 L 154,79 L 154,119 C 136,123 120,132 107,144 Z"
              fill="#ffffff"
            />
          </mask>
          <linearGradient id="{uid}-shade-right" x1="0" y1="0.5" x2="1" y2="0.5">
            <stop offset="0%" stop-color="#000000" stop-opacity="0.56" />
            <stop offset="55%" stop-color="#000000" stop-opacity="0.14" />
            <stop offset="100%" stop-color="#ffffff" stop-opacity="0.1" />
          </linearGradient>
        </defs>
        <path
          class="book-svg-primary"
          mask="url(#{uid}-cutout-mask)"
          d="M 100,84 L 147,46 C 156,40 164,44 164,56 L 164,126 C 140,130 118,140 100,154 Z"
        />
        <path
          class="book-svg-primary"
          d="M 106,150 C 122,136 138,127 158,123 L 158,127 C 138,131 122,141 106,154 Z"
        />
        <path
          class="book-svg-coral"
          d="M 107,108 L 154,79 L 154,119 C 136,123 120,132 107,144 Z"
        />
        <rect
          bind:this={shadeRightEl}
          x="100"
          y="0"
          width="100"
          height="200"
          fill="url(#{uid}-shade-right)"
          clip-path="url(#{uid}-clip-right)"
          mask="url(#{uid}-shade-mask)"
          opacity="0"
        />
      </svg>
    </div>
  </div>
{/snippet}

{#if interactive}
  <button
    type="button"
    data-no-touch-guard
    aria-label={ariaLabel}
    aria-pressed={isVanishedTarget}
    onclick={toggleFold}
    onpointerdown={onPointerDown}
    onpointerup={releasePress}
    onpointerleave={releasePress}
    onpointercancel={releasePress}
    class="book-logo-shell book-logo-interactive"
    style="width: {boxW}px; height: {boxH}px; perspective: {perspectivePx}px; opacity: {hidden
      ? 0
      : 1};"
  >
    {@render bookAssembly()}
  </button>
{:else}
  <div
    class="book-logo-shell"
    style="width: {boxW}px; height: {boxH}px; perspective: {perspectivePx}px; opacity: {hidden
      ? 0
      : 1};"
    aria-hidden="true"
  >
    {#if showShadow}
      <div
        bind:this={shadowEl}
        class="book-shadow"
        style="width: {Math.round(size * 0.59)}px; height: {Math.max(8, Math.round(size * 0.08))}px; bottom: {Math.round(size * 0.11)}px;"
      ></div>
    {/if}

    {@render bookAssembly()}
  </div>
{/if}
<style>
  .book-logo-shell {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    overflow: visible;
    contain: layout style;
    user-select: none;
    -webkit-user-select: none;
  }

  .book-logo-interactive {
    border: none;
    padding: 0;
    background: transparent;
    cursor: pointer;
    touch-action: manipulation;
  }

  .book-3d {
    position: relative;
    flex-shrink: 0;
    transform-style: preserve-3d;
    will-change: transform, opacity;
  }

  .book-wing {
    position: absolute;
    top: 0;
    width: 50%;
    height: 100%;
    transform-style: preserve-3d;
    backface-visibility: visible;
    will-change: transform;
  }

  .book-wing-left {
    left: 0;
    transform-origin: right center;
  }

  .book-wing-right {
    left: 50%;
    transform-origin: left center;
  }

  .book-wing svg {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  .book-svg-primary {
    fill: var(--book-logo-primary);
  }

  .book-logo-interactive .book-svg-primary {
    transition: fill 450ms cubic-bezier(0.32, 0.72, 0, 1);
  }

  .book-svg-coral {
    fill: var(--book-logo-coral);
  }

  .book-shadow {
    position: absolute;
    border-radius: 50%;
    background: radial-gradient(
      ellipse at center,
      var(--book-logo-shadow) 0%,
      color-mix(in srgb, var(--book-logo-shadow) 45%, transparent) 44%,
      transparent 76%
    );
    pointer-events: none;
    will-change: transform, opacity;
  }
</style>
