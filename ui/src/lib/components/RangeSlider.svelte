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

  interface Props {
    value: number;
    min: number;
    max: number;
    step?: number;
    ariaLabel?: string;
    class?: string;
    instantTouch?: boolean;
    onInput: (value: number) => void;
    onDragStart?: () => void;
    onDragEnd?: () => void;
  }

  let {
    value,
    min,
    max,
    step = 1,
    ariaLabel = "",
    class: className = "",
    instantTouch = false,
    onInput,
    onDragStart,
    onDragEnd,
  }: Props = $props();

  let trackEl = $state<HTMLDivElement | null>(null);
  let fillEl = $state<HTMLDivElement | null>(null);
  let thumbEl = $state<HTMLDivElement | null>(null);
  let dragging = $state(false);
  let activePointerId: number | null = null;
  let startX = 0;
  let startY = 0;
  let startTime = 0;
  let abortedByScroll = false;
  let trackWidth = 0;
  let initialized = false;

  const HORIZONTAL_ENGAGE_PX = 10;
  const VERTICAL_ABORT_PX = 6;
  const TAP_SLOP_PX = 8;

  const percent = $derived.by(() => {
    const span = max - min;
    if (span <= 0) return 0;
    return clamp(((value - min) / span) * 100, 0, 100);
  });

  const spPercent = new Spring(0);
  const spThumbScale = new Spring(1);
  let driver: SpringDriverHandle | null = null;

  function renderVisuals() {
    const p = clamp(spPercent.x, 0, 100);
    const ratio = p / 100;
    const baseScale = clamp(spThumbScale.x, 0.85, 1.32);

    // 14% velocity-coupled X/Y elasticity during fast glide or scrub
    const phaseRatio = SPRING_PHYSICS.elasticity / 100;
    const speedPct = Math.abs(spPercent.v);
    const stretch = clamp((speedPct / 260) * phaseRatio, 0, phaseRatio);
    const sx = baseScale * (1 + stretch);
    const sy = baseScale * (1 - stretch * 0.62);

    if (fillEl) {
      fillEl.style.transform = `scaleX(${ratio.toFixed(4)})`;
    }

    if (thumbEl) {
      if (trackWidth > 0) {
        const px = ratio * trackWidth;
        thumbEl.style.left = "0px";
        thumbEl.style.transform = `translate3d(${px.toFixed(2)}px, -50%, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1)`;
      } else {
        thumbEl.style.left = `${p.toFixed(2)}%`;
        thumbEl.style.transform = `translate3d(0, -50%, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1)`;
      }
    }
  }

  function snapValue(raw: number): number {
    const clamped = clamp(raw, min, max);
    const safeStep = step > 0 ? step : 1;
    const steps = Math.round((clamped - min) / safeStep);
    const snapped = min + steps * safeStep;
    const precision = String(safeStep).includes(".") ? String(safeStep).split(".")[1].length : 0;
    return clamp(Number(snapped.toFixed(precision)), min, max);
  }

  function valueFromClientX(clientX: number): number {
    if (!trackEl) return value;
    const rect = trackEl.getBoundingClientRect();
    if (rect.width <= 0) return value;
    trackWidth = rect.width;
    const ratio = clamp((clientX - rect.left) / rect.width, 0, 1);
    return snapValue(min + ratio * (max - min));
  }

  function emitIfChanged(next: number) {
    if (next !== value) {
      onInput(next);
    }
  }

  function beginDrag(pointerId: number, clientX: number) {
    if (!dragging) {
      dragging = true;
      spThumbScale.target = 1.18;
      if (thumbEl) thumbEl.style.willChange = "transform";
      if (fillEl) fillEl.style.willChange = "transform";
      onDragStart?.();
      driver?.wake();
    }
    try {
      trackEl?.setPointerCapture(pointerId);
    } catch {
    }
    emitIfChanged(valueFromClientX(clientX));
  }

  function finishDrag(pointerId: number) {
    const wasDragging = dragging;
    dragging = false;
    spThumbScale.target = 1;
    driver?.wake();
    if (trackEl?.hasPointerCapture(pointerId)) {
      try {
        trackEl.releasePointerCapture(pointerId);
      } catch {
      }
    }
    if (wasDragging) {
      onDragEnd?.();
    }
  }

  function onPointerDown(e: PointerEvent) {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    activePointerId = e.pointerId;
    startX = e.clientX;
    startY = e.clientY;
    startTime = performance.now();
    abortedByScroll = false;

    if (e.pointerType === "mouse" || instantTouch) {
      beginDrag(e.pointerId, e.clientX);
    } else {
      // Touch inside scrollable views: defer value changes until gesture is proven horizontal drag
      // or deliberate tap, so vertical scrolling over the slider never alters the setting.
      dragging = false;
      spThumbScale.target = 1.08;
      driver?.wake();
    }
  }

  function onPointerMove(e: PointerEvent) {
    if (activePointerId !== e.pointerId || abortedByScroll) return;
    if (!dragging) {
      const dx = Math.abs(e.clientX - startX);
      const dy = Math.abs(e.clientY - startY);
      if (dy >= VERTICAL_ABORT_PX && dy >= dx) {
        abortedByScroll = true;
        activePointerId = null;
        spThumbScale.target = 1;
        driver?.wake();
        return;
      }
      if (dx >= HORIZONTAL_ENGAGE_PX && dx > dy * 1.25) {
        beginDrag(e.pointerId, e.clientX);
      } else {
        return;
      }
    }
    e.preventDefault();
    emitIfChanged(valueFromClientX(e.clientX));
  }

  function onPointerUp(e: PointerEvent) {
    if (activePointerId !== e.pointerId) return;
    const wasDragging = dragging;
    const wasAborted = abortedByScroll;
    activePointerId = null;
    abortedByScroll = false;
    finishDrag(e.pointerId);
    if (!wasDragging && !wasAborted) {
      const dist = Math.hypot(e.clientX - startX, e.clientY - startY);
      const elapsed = performance.now() - startTime;
      if (dist <= TAP_SLOP_PX && elapsed <= 350) {
        emitIfChanged(valueFromClientX(e.clientX));
        onDragEnd?.();
      }
    }
  }

  function onPointerCancel(e: PointerEvent) {
    if (activePointerId !== e.pointerId) return;
    activePointerId = null;
    abortedByScroll = true;
    finishDrag(e.pointerId);
  }

  function onKeyDown(e: KeyboardEvent) {
    const safeStep = step > 0 ? step : 1;
    let next: number | null = null;
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") next = snapValue(value - safeStep);
    else if (e.key === "ArrowRight" || e.key === "ArrowUp") next = snapValue(value + safeStep);
    else if (e.key === "Home") next = min;
    else if (e.key === "End") next = max;
    if (next !== null) {
      e.preventDefault();
      emitIfChanged(next);
    }
  }

  onMount(() => {
    spPercent.snap(percent);
    spThumbScale.snap(1);
    initialized = true;

    let ro: ResizeObserver | null = null;
    if (trackEl) {
      trackWidth = trackEl.clientWidth;
      if (typeof ResizeObserver === "function") {
        ro = new ResizeObserver((entries) => {
          const w = entries[0]?.contentRect.width ?? trackEl?.clientWidth ?? 0;
          if (w > 0) {
            trackWidth = w;
            renderVisuals();
          }
        });
        ro.observe(trackEl);
      }
    }

    driver = registerSpringDriver({
      step(fixedDt) {
        const posSpec = dragging ? SPRING_PRESETS.sliderDrag : SPRING_PRESETS.primary;
        spPercent.step(fixedDt, posSpec.stiffness, posSpec.dampingRatio);
        spThumbScale.step(
          fixedDt,
          dragging ? SPRING_PRESETS.press.stiffness : SPRING_PHYSICS.stiffness,
          dragging ? 0.68 : SPRING_PHYSICS.bounce
        );
      },
      render: renderVisuals,
      isSettled() {
        return (
          !dragging &&
          spPercent.isSettled(0.05, 0.25) &&
          spThumbScale.isSettled(0.0006, 0.0025)
        );
      },
      onSettle() {
        spPercent.snap(percent);
        spThumbScale.snap(1);
        renderVisuals();
        if (thumbEl) thumbEl.style.willChange = "";
        if (fillEl) fillEl.style.willChange = "";
      },
    });

    renderVisuals();

    const onVisibilityChange = () => {
      if (typeof document !== "undefined" && !document.hidden && trackEl) {
        trackWidth = trackEl.clientWidth;
        renderVisuals();
      }
    };
    if (typeof document !== "undefined") {
      document.addEventListener("visibilitychange", onVisibilityChange);
    }

    return () => {
      ro?.disconnect();
      if (typeof document !== "undefined") {
        document.removeEventListener("visibilitychange", onVisibilityChange);
      }
    };
  });

  $effect(() => {
    const targetPct = percent;
    if (!initialized) {
      spPercent.snap(targetPct);
      renderVisuals();
      return;
    }
    if (Math.abs(spPercent.target - targetPct) > 0.001) {
      spPercent.target = targetPct;
      if (thumbEl) thumbEl.style.willChange = "transform";
      if (fillEl) fillEl.style.willChange = "transform";
      driver?.wake();
    }
  });

  onDestroy(() => {
    driver?.destroy();
    driver = null;
  });
</script>

<div
  bind:this={trackEl}
  data-no-touch-guard
  role="slider"
  tabindex="0"
  aria-label={ariaLabel}
  aria-valuemin={min}
  aria-valuemax={max}
  aria-valuenow={value}
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointercancel={onPointerCancel}
  onkeydown={onKeyDown}
  class="range-slider relative flex h-8 cursor-pointer items-center select-none {className}"
  style="touch-action: {instantTouch ? 'none' : 'pan-y'};"
>
  <div
    class="relative h-1.5 w-full overflow-hidden rounded-full"
    style="background-color: var(--icon-tile);"
  >
    <div
      bind:this={fillEl}
      class="range-fill absolute inset-0 rounded-full"
      style="background-color: var(--primary-fill);"
    ></div>
  </div>
  <div
    bind:this={thumbEl}
    class="range-thumb pointer-events-none absolute top-1/2 h-[18px] w-[18px] rounded-full"
    style="background-color: var(--primary-fill); border: 2px solid var(--surface); box-shadow: 0 1px 4px rgba(0, 0, 0, 0.24);"
  ></div>
</div>

<style>
  .range-fill {
    transform-origin: left center;
  }

  .range-thumb {
    left: 0;
    margin-left: -9px;
    transform: translate3d(0, -50%, 0);
    transform-origin: center center;
  }
</style>
