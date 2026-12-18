<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import {
    clamp,
    registerSpringDriver,
    Spring,
    SPRING_PHYSICS,
    SPRING_PRESETS,
    type SpringDriverHandle,
  } from "../springEngine";

  let {
    checked = false,
    disabled = false,
    ariaLabel = "",
    size = "md",
    onchange,
  }: {
    checked: boolean;
    disabled?: boolean;
    ariaLabel?: string;
    size?: "sm" | "md";
    onchange: (checked: boolean) => void;
  } = $props();

  let trackEl = $state<HTMLButtonElement | null>(null);
  let thumbEl = $state<HTMLSpanElement | null>(null);
  let pressed = false;
  let initialized = false;

  const travelPx = $derived(size === "sm" ? 16 : 18);

  const spTravel = new Spring(0);
  const spPress = new Spring(1);
  let driver: SpringDriverHandle | null = null;

  function renderVisuals() {
    const phaseRatio = SPRING_PHYSICS.elasticity / 100;
    const trackScale = clamp(spPress.x, 0.88, 1.06);

    if (trackEl) {
      trackEl.style.transform = `scale3d(${trackScale.toFixed(4)}, ${trackScale.toFixed(4)}, 1)`;
    }

    if (thumbEl) {
      const tx = spTravel.x * travelPx;
      // 14% elasticity: horizontal stretch from thumb velocity + subtle press squish
      const velStretch = clamp((Math.abs(spTravel.v) / 14) * phaseRatio, 0, phaseRatio);
      const pressSquish = clamp((1 - spPress.x) * 1.8, 0, 0.14);
      const sx = 1 + velStretch + pressSquish;
      const sy = 1 - (velStretch + pressSquish) * 0.56;
      thumbEl.style.transform = `translate3d(${tx.toFixed(2)}px, 0, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1)`;
    }
  }

  function triggerToggle() {
    if (disabled) return;
    onchange(!checked);
  }

  function onPointerDown(e: PointerEvent) {
    if (disabled) return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    pressed = true;
    spPress.target = 0.94;
    if (trackEl) trackEl.style.willChange = "transform";
    if (thumbEl) thumbEl.style.willChange = "transform";
    driver?.wake();
  }

  function releasePress() {
    if (!pressed && spPress.target === 1) return;
    pressed = false;
    spPress.target = 1;
    driver?.wake();
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (disabled) return;
    if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      triggerToggle();
    }
  }

  onMount(() => {
    spTravel.snap(checked ? 1 : 0);
    spPress.snap(1);
    initialized = true;

    driver = registerSpringDriver({
      step(fixedDt) {
        spTravel.step(fixedDt, SPRING_PHYSICS.stiffness, SPRING_PHYSICS.bounce);
        spPress.step(
          fixedDt,
          pressed ? SPRING_PRESETS.press.stiffness : SPRING_PHYSICS.stiffness,
          pressed ? 0.68 : SPRING_PHYSICS.bounce
        );
      },
      render: renderVisuals,
      isSettled() {
        return (
          !pressed &&
          spTravel.isSettled(0.0008, 0.003) &&
          spPress.isSettled(0.0006, 0.0025)
        );
      },
      onSettle() {
        spTravel.snap(checked ? 1 : 0);
        spPress.snap(1);
        renderVisuals();
        if (trackEl) {
          trackEl.style.transform = "";
          trackEl.style.willChange = "";
        }
        if (thumbEl) {
          thumbEl.style.willChange = "";
        }
      },
    });

    renderVisuals();
  });

  $effect(() => {
    const target = checked ? 1 : 0;
    void travelPx;
    if (!initialized) {
      spTravel.snap(target);
      renderVisuals();
      return;
    }
    if (spTravel.target !== target) {
      spTravel.target = target;
      if (thumbEl) thumbEl.style.willChange = "transform";
      driver?.wake();
    } else {
      renderVisuals();
    }
  });

  onDestroy(() => {
    driver?.destroy();
    driver = null;
  });
</script>

<button
  bind:this={trackEl}
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={ariaLabel || undefined}
  {disabled}
  onpointerdown={onPointerDown}
  onpointerup={releasePress}
  onpointercancel={releasePress}
  onpointerleave={releasePress}
  onclick={triggerToggle}
  onkeydown={handleKeyDown}
  class="sw-track {size === 'sm' ? 'sw-sm' : 'sw-md'}"
  class:sw-checked={checked}
>
  <span bind:this={thumbEl} class="sw-thumb" aria-hidden="true"></span>
</button>

<style>
  .sw-track {
    position: relative;
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    border-radius: 9999px;
    border: 1px solid var(--border-strong);
    background-color: var(--icon-tile);
    padding: 2px;
    cursor: pointer;
    user-select: none;
    transition:
      background-color 200ms var(--ease-out),
      border-color 200ms var(--ease-out);
  }

  .sw-md {
    --track-w: 44px;
    --track-h: 26px;
    --thumb-size: 20px;
    width: var(--track-w);
    height: var(--track-h);
  }

  .sw-sm {
    --track-w: 38px;
    --track-h: 22px;
    --thumb-size: 16px;
    width: var(--track-w);
    height: var(--track-h);
  }

  .sw-track.sw-checked {
    background-color: var(--primary-fill);
    border-color: var(--primary-fill);
  }

  .sw-track:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .sw-thumb {
    display: block;
    width: var(--thumb-size);
    height: var(--thumb-size);
    border-radius: 9999px;
    background-color: var(--surface);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.22);
    transform-origin: center center;
    transition: background-color 200ms var(--ease-out);
  }

  .sw-track.sw-checked .sw-thumb {
    background-color: var(--primary-fg);
  }
</style>
