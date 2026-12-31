<script lang="ts">
  import { untrack } from "svelte";
  import { onDestroy, onMount, tick } from "svelte";
  import { ArrowDownUp, Check, ChevronDown } from "lucide-svelte";
  import { acquireBodyScrollLock, releaseBodyScrollLock } from "../portal";
  import {
    clamp,
    getMorphSpringParams,
    lerp,
    mapRange,
    registerSpringDriver,
    Spring,
    SPRING_PRESETS,
    type SpringDriverHandle,
  } from "../springEngine";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";

  export interface SortOption {
    id: string;
    label: string;
  }

  let {
    variant = "icon",
    prefix = "Sort",
    options,
    value,
    direction,
    directionLabels = { desc: "Descending", asc: "Ascending" },
    onSelect,
    onToggleDirection,
  }: {
    variant?: "icon" | "colon";
    prefix?: string;
    options: readonly SortOption[];
    value: string;
    direction?: "asc" | "desc";
    directionLabels?: { desc: string; asc: string };
    onSelect: (id: string) => void;
    onToggleDirection?: (dir: "asc" | "desc") => void;
  } = $props();

  const BTN_H = 36;
  const BTN_R = 18;
  const MENU_R = 20;
  const ITEM_H = 42;
  const MENU_PAD_Y = 8;
  const DIVIDER_H = 9;
  const STAGE_PAD_X = 16;
  const STAGE_PAD_T = 10;
  const STAGE_PAD_B = 28;

  const svgUid = `sort-morph-${Math.random().toString(36).slice(2, 8)}`;

  let open = $state(false);
  let measuredW = $state(140);

  const currentLabel = $derived(options.find((o) => o.id === value)?.label ?? options[0]?.label ?? "");
  const oneHanded = $derived(settingsStore.value.accessibility.oneHandedMode);
  const isRightAnchored = $derived(oneHanded === "right");
  const isDark = $derived(settingsStore.resolvedTheme === "dark");

  const hasDirection = $derived(Boolean(direction && onToggleDirection));
  const btnW = $derived(Math.max(108, measuredW));
  const menuW = $derived(Math.max(204, btnW));
  const menuH = $derived(
    options.length * ITEM_H + (hasDirection ? DIVIDER_H + 2 * ITEM_H : 0) + MENU_PAD_Y * 2
  );
  const stageW = $derived(menuW + STAGE_PAD_X * 2);
  const stageH = $derived(menuH + STAGE_PAD_T + STAGE_PAD_B);

  let measureEl = $state<HTMLDivElement | null>(null);
  let backdropEl = $state<HTMLButtonElement | null>(null);
  let glassBackdropEl = $state<HTMLDivElement | null>(null);
  let morphRectEl = $state<SVGRectElement | null>(null);
  let menuClipEl = $state<HTMLDivElement | null>(null);
  let menuContentEl = $state<HTMLDivElement | null>(null);
  let triggerLayerEl = $state<HTMLDivElement | null>(null);
  let openHitBtnEl = $state<HTMLButtonElement | null>(null);

  const spW = new Spring(0);
  const spH = new Spring(0);
  const spR = new Spring(0);
  const spPress = new Spring(1);
  const spCloseBounce = new Spring(1);

  let wasClosing = false;
  let closeBounceTriggered = false;
  let openedAtMs = 0;
  let pressPointerId: number | null = null;
  let pressStartX = 0;
  let pressStartY = 0;
  let pressDragged = false;
  let driver: SpringDriverHandle | null = null;
  let scrollLockHeld = false;

  function syncScrollLock(locked: boolean) {
    if (locked === scrollLockHeld) return;
    scrollLockHeld = locked;
    if (locked) acquireBodyScrollLock();
    else releaseBodyScrollLock();
  }

  function renderFrame() {
    const pW = spW.x;
    const pH = spH.x;
    const pR = spR.x;
    const curBtnW = btnW;
    const curMenuW = menuW;
    const curMenuH = menuH;
    const curStageW = stageW;
    const curStageH = stageH;

    const closeFactor = clamp(1 - pH * 2.2, 0, 1);
    const pillScale = lerp(1, spPress.x * spCloseBounce.x, closeFactor);

    const curW = Math.max(24, lerp(curBtnW, curMenuW, pW) * pillScale);
    const curH = Math.max(20, lerp(BTN_H, curMenuH, pH) * pillScale);

    const centerShiftX = (1 - pillScale) * curBtnW * 0.5 * closeFactor;
    const centerShiftY = (1 - pillScale) * BTN_H * 0.5 * closeFactor;
    const rectX = isRightAnchored
      ? curStageW - STAGE_PAD_X - centerShiftX - curW
      : STAGE_PAD_X + centerShiftX;
    const rectY = STAGE_PAD_T + centerShiftY;

    const maxR = Math.min(curW, curH) * 0.5;
    const curR = clamp(lerp(BTN_R, MENU_R, clamp(pR, 0, 1.1)), 6, maxR);

    if (morphRectEl) {
      morphRectEl.setAttribute("x", rectX.toFixed(3));
      morphRectEl.setAttribute("y", rectY.toFixed(3));
      morphRectEl.setAttribute("width", curW.toFixed(3));
      morphRectEl.setAttribute("height", curH.toFixed(3));
      morphRectEl.setAttribute("rx", curR.toFixed(3));
      morphRectEl.setAttribute("ry", curR.toFixed(3));
    }

    const pAvg = (pW + pH) * 0.5;
    const menuInteractive = open && pAvg > 0.5;

    if (menuClipEl || glassBackdropEl) {
      const insetTop = Math.max(0, rectY);
      const insetRight = Math.max(0, curStageW - (rectX + curW));
      const insetBottom = Math.max(0, curStageH - (rectY + curH));
      const insetLeft = Math.max(0, rectX);
      const clipVal = `inset(${insetTop.toFixed(2)}px ${insetRight.toFixed(2)}px ${insetBottom.toFixed(2)}px ${insetLeft.toFixed(2)}px round ${curR.toFixed(2)}px)`;
      if (glassBackdropEl) {
        glassBackdropEl.style.clipPath = clipVal;
      }
      if (menuClipEl) {
        menuClipEl.style.clipPath = clipVal;
        menuClipEl.style.pointerEvents = menuInteractive ? "auto" : "none";
      }
    }

    if (menuContentEl) {
      const contentScale = 0.78 + 0.22 * pAvg;
      const contentOpacity = open
        ? mapRange(pAvg, 0.2, 0.65, 0, 1)
        : mapRange(pAvg, 0.32, 0.76, 0, 1);

      const tx = rectX + (curW - curMenuW) * 0.5;
      const ty = rectY + (curH - curMenuH) * 0.5;
      menuContentEl.style.transform = `translate3d(${tx.toFixed(2)}px, ${ty.toFixed(2)}px, 0) scale3d(${contentScale.toFixed(4)}, ${contentScale.toFixed(4)}, 1)`;
      menuContentEl.style.opacity = contentOpacity.toFixed(3);
      menuContentEl.style.pointerEvents = menuInteractive ? "auto" : "none";
    }

    if (triggerLayerEl) {
      const trigOpacity = mapRange(pAvg, 0.0, 0.26, 1, 0);
      const trigScale = mapRange(pAvg, 0.0, 0.26, 1, 0.86) * pillScale;
      const trigX = rectX + (curW - curBtnW) * 0.5;
      const trigY = rectY + (curH - BTN_H) * 0.5;
      triggerLayerEl.style.transform = `translate3d(${trigX.toFixed(2)}px, ${trigY.toFixed(2)}px, 0) scale3d(${trigScale.toFixed(4)}, ${trigScale.toFixed(4)}, 1)`;
      triggerLayerEl.style.opacity = trigOpacity.toFixed(3);
    }

    if (openHitBtnEl) {
      openHitBtnEl.style.pointerEvents = !open && pAvg < 0.25 ? "auto" : "none";
    }

    if (backdropEl) {
      const scrimOpacity = clamp(pAvg, 0, 1);
      backdropEl.style.opacity = scrimOpacity.toFixed(3);
      backdropEl.style.pointerEvents = open ? "auto" : "none";
      backdropEl.style.visibility = scrimOpacity > 0.005 || open ? "visible" : "hidden";
    }
  }

  function setOpen(nextOpen: boolean) {
    if (nextOpen === open && spH.target === (nextOpen ? 1 : 0)) return;
    open = nextOpen;
    syncScrollLock(nextOpen);
    const target = nextOpen ? 1 : 0;
    spW.target = target;
    spH.target = target;
    spR.target = target;

    if (!nextOpen) {
      wasClosing = true;
      closeBounceTriggered = false;
    } else {
      openedAtMs = typeof performance !== "undefined" ? performance.now() : Date.now();
      wasClosing = false;
      spCloseBounce.target = 1;
    }
    driver?.wake();
  }

  function onBackdropClick(e: MouseEvent) {
    e.stopPropagation();
    if (!open) return;
    const now = typeof performance !== "undefined" ? performance.now() : Date.now();
    if (e.detail !== 0 && now - openedAtMs < 180) return;
    setOpen(false);
  }

  function onOpenPointerDown(e: PointerEvent) {
    if (open) return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    e.stopPropagation();
    pressPointerId = e.pointerId;
    pressStartX = e.clientX;
    pressStartY = e.clientY;
    pressDragged = false;
    spPress.target = 0.93;
    driver?.wake();
  }

  function onOpenPointerMove(e: PointerEvent) {
    if (pressPointerId !== e.pointerId) return;
    if (Math.hypot(e.clientX - pressStartX, e.clientY - pressStartY) > 16) {
      pressDragged = true;
      releaseOpenPress();
    }
  }

  function onOpenPointerUp(e: PointerEvent) {
    if (pressPointerId !== e.pointerId) return;
    e.stopPropagation();
    if (Math.hypot(e.clientX - pressStartX, e.clientY - pressStartY) > 16) {
      pressDragged = true;
    }
    pressPointerId = null;
    spPress.target = 1.0;
    driver?.wake();
  }

  function onOpenClick(e: MouseEvent) {
    e.stopPropagation();
    const dragged = e.detail !== 0 && pressDragged;
    pressDragged = false;
    if (dragged || open) return;
    setOpen(true);
  }

  function releaseOpenPress() {
    if (pressPointerId === null && spPress.target === 1) return;
    pressPointerId = null;
    spPress.target = 1.0;
    driver?.wake();
  }

  onMount(() => {
    const syncWidth = () => {
      if (measureEl) {
        const w = Math.ceil(measureEl.getBoundingClientRect().width);
        if (w > 0 && Math.abs(w - measuredW) >= 1) {
          measuredW = w;
        }
      }
    };
    syncWidth();

    let ro: ResizeObserver | null = null;
    if (measureEl && typeof ResizeObserver === "function") {
      ro = new ResizeObserver(syncWidth);
      ro.observe(measureEl);
    }

    driver = registerSpringDriver({
      step(fixedDt) {
        const { kH, kW, zMain, kR, zR } = getMorphSpringParams(open);
        spH.step(fixedDt, kH, zMain);
        spW.step(fixedDt, kW, zMain);
        spR.step(fixedDt, kR, zR);
        spPress.step(fixedDt, SPRING_PRESETS.press.stiffness, 0.65);
        spCloseBounce.step(
          fixedDt,
          SPRING_PRESETS.closeBounce.stiffness,
          SPRING_PRESETS.closeBounce.dampingRatio
        );

        if (wasClosing && !closeBounceTriggered && spH.x < 0.08 && spH.v < -0.5) {
          closeBounceTriggered = true;
          spCloseBounce.v = -1.8;
        }
      },
      render: renderFrame,
      isSettled() {
        return (
          spH.isSettled(0.0005, 0.002) &&
          spW.isSettled(0.0005, 0.002) &&
          spR.isSettled(0.0005, 0.002) &&
          spPress.isSettled(0.0005, 0.002) &&
          spCloseBounce.isSettled(0.0005, 0.002)
        );
      },
      onSettle() {
        const target = open ? 1 : 0;
        spH.snap(target);
        spW.snap(target);
        spR.snap(target);
        spPress.snap(1);
        spCloseBounce.snap(1);
        renderFrame();
      },
    });

    void tick().then(() => {
      syncWidth();
      renderFrame();
    });

    return () => {
      ro?.disconnect();
    };
  });

  onDestroy(() => {
    syncScrollLock(false);
    driver?.destroy();
    driver = null;
  });

  $effect(() => {
    void router.transitionSeq;
    untrack(() => {
      if (open) {
        setOpen(false);
      }
    });
  });

  $effect(() => {
    void btnW;
    void menuW;
    void menuH;
    void isRightAnchored;
    renderFrame();
  });

  $effect(() => {
    if (!open) return;
    return router.registerBackInterceptor(() => {
      if (open) {
        setOpen(false);
        return true;
      }
      return false;
    });
  });

  function pick(id: string) {
    onSelect(id);
    setOpen(false);
  }

  function pickDir(dir: "asc" | "desc") {
    onToggleDirection?.(dir);
    setOpen(false);
  }
</script><button
  bind:this={backdropEl}
  type="button"
  data-no-touch-guard
  aria-label="Close"
  ontouchmove={(e) => {
    if (open) e.preventDefault();
  }}
  onclick={onBackdropClick}
  class="sort-morph-backdrop fixed inset-0 z-30"
></button>

<div class="sortbar-shell flex w-full items-center">
  <div class="relative inline-flex items-center" style="width: {btnW}px; height: {BTN_H}px;">

    <div
      bind:this={measureEl}
      aria-hidden="true"
      class="pointer-events-none invisible inline-flex h-[36px] items-center gap-1.5 whitespace-nowrap px-3 text-[13px]"
    >
      {#if variant === "icon"}
        <ArrowDownUp size={15} strokeWidth={1.9} />
        <span>{prefix}</span>
      {:else}
        <span>{prefix}:</span>
      {/if}
      <span class="font-bold">{currentLabel}</span>
      <ChevronDown size={14} strokeWidth={2.2} />
    </div>

    <div
      class="sort-morph-stage pointer-events-none absolute z-40"
      style="width: {stageW}px; height: {stageH}px; top: -{STAGE_PAD_T}px; {isRightAnchored
        ? `right: -${STAGE_PAD_X}px;`
        : `left: -${STAGE_PAD_X}px;`}"
    >
      <div bind:this={glassBackdropEl} class="sort-morph-glass" aria-hidden="true"></div>

      <svg
        class="sort-morph-svg"
        viewBox="0 0 {stageW} {stageH}"
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id="{svgUid}-rim" x1="0" y1="0" x2="0" y2="1">
            <stop
              offset="0%"
              stop-color={isDark ? "rgba(255,255,255,0.24)" : "rgba(255,255,255,0.94)"}
            />
            <stop
              offset="40%"
              stop-color={isDark ? "rgba(255,255,255,0.1)" : "rgba(0,0,0,0.08)"}
            />
            <stop
              offset="100%"
              stop-color={isDark ? "rgba(255,255,255,0.08)" : "rgba(0,0,0,0.12)"}
            />
          </linearGradient>

          <linearGradient id="{svgUid}-surface" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="var(--nav-morph-top)" />
            <stop offset="32%" stop-color="var(--nav-morph-mid)" />
            <stop offset="100%" stop-color="var(--nav-morph-bottom)" />
          </linearGradient>

          <filter id="{svgUid}-shadow" x="-24%" y="-20%" width="148%" height="156%">
            <feDropShadow
              dx="0"
              dy="8"
              stdDeviation="10"
              flood-color="#000000"
              flood-opacity={isDark ? "0.48" : "0.14"}
            />
          </filter>
        </defs>

        <rect
          bind:this={morphRectEl}
          x={isRightAnchored ? stageW - STAGE_PAD_X - btnW : STAGE_PAD_X}
          y={STAGE_PAD_T}
          width={btnW}
          height={BTN_H}
          rx={BTN_R}
          ry={BTN_R}
          fill="url(#{svgUid}-surface)"
          stroke="url(#{svgUid}-rim)"
          stroke-width="1.1"
          filter="url(#{svgUid}-shadow)"
        />
      </svg>

      <div bind:this={menuClipEl} class="sort-morph-clip">
        <div
          bind:this={menuContentEl}
          role="menu"
          class="sort-morph-content"
          style="width: {menuW}px; height: {menuH}px;"
        >
          {#each options as opt (opt.id)}
            {@const active = opt.id === value}
            <button
              type="button"
              role="menuitemradio"
              aria-checked={active}
              data-no-touch-guard
              onclick={() => pick(opt.id)}
              class="sort-morph-item"
              class:is-active={active}
            >
              <span class="truncate">{opt.label}</span>
              {#if active}
                <Check size={15} strokeWidth={2.4} class="shrink-0" />
              {/if}
            </button>
          {/each}

          {#if hasDirection}
            <div class="sort-morph-divider" aria-hidden="true"></div>
            <button
              type="button"
              role="menuitemradio"
              aria-checked={direction === "desc"}
              data-no-touch-guard
              onclick={() => pickDir("desc")}
              class="sort-morph-item"
              class:is-active={direction === "desc"}
            >
              <span class="truncate">{directionLabels.desc}</span>
              {#if direction === "desc"}
                <Check size={15} strokeWidth={2.4} class="shrink-0" />
              {/if}
            </button>
            <button
              type="button"
              role="menuitemradio"
              aria-checked={direction === "asc"}
              data-no-touch-guard
              onclick={() => pickDir("asc")}
              class="sort-morph-item"
              class:is-active={direction === "asc"}
            >
              <span class="truncate">{directionLabels.asc}</span>
              {#if direction === "asc"}
                <Check size={15} strokeWidth={2.4} class="shrink-0" />
              {/if}
            </button>
          {/if}
        </div>
      </div>

      <div
        bind:this={triggerLayerEl}
        aria-hidden="true"
        class="sort-morph-trigger"
        style="width: {btnW}px; height: {BTN_H}px;"
      >
        {#if variant === "icon"}
          <ArrowDownUp size={15} strokeWidth={1.9} style="color: var(--text-muted);" />
          <span style="color: var(--text-muted);">{prefix}</span>
        {:else}
          <span style="color: var(--text-muted);">{prefix}:</span>
        {/if}
        <span class="font-bold" style="color: var(--text);">{currentLabel}</span>
        <ChevronDown size={14} strokeWidth={2.2} style="color: var(--text);" />
      </div>

      <button
        bind:this={openHitBtnEl}
        type="button"
        data-no-touch-guard
        aria-label="{prefix}: {currentLabel}"
        aria-expanded={open}
        onclick={onOpenClick}
        onpointerdown={onOpenPointerDown}
        onpointermove={onOpenPointerMove}
        onpointerup={onOpenPointerUp}
        onpointerleave={releaseOpenPress}
        onpointercancel={releaseOpenPress}
        class="sort-morph-hit"
        style="width: {btnW + 8}px; height: {BTN_H + 8}px; top: {STAGE_PAD_T - 4}px; {isRightAnchored
          ? `right: ${STAGE_PAD_X - 4}px;`
          : `left: ${STAGE_PAD_X - 4}px;`}"
      ></button>
    </div>
  </div>
</div>
<style>
  .sort-morph-backdrop {
    background-color: var(--nav-morph-scrim);
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
    touch-action: none;
    border: none;
    padding: 0;
  }

  .sort-morph-stage {
    user-select: none;
    touch-action: manipulation;
  }

  .sort-morph-glass {
    position: absolute;
    inset: 0;
    z-index: 15;
    pointer-events: none;
    will-change: clip-path;
    -webkit-backdrop-filter: blur(var(--nav-morph-blur, 3px)) saturate(1.15);
    backdrop-filter: blur(var(--nav-morph-blur, 3px)) saturate(1.15);
  }

  .sort-morph-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 20;
    overflow: visible;
  }

  .sort-morph-clip {
    position: absolute;
    inset: 0;
    z-index: 25;
    pointer-events: none;
    will-change: clip-path;
  }

  .sort-morph-content {
    position: absolute;
    left: 0;
    top: 0;
    padding: 8px 6px;
    display: flex;
    flex-direction: column;
    transform-origin: center center;
    will-change: transform, opacity;
    pointer-events: none;
  }

  .sort-morph-item {
    height: 42px;
    width: 100%;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 0 12px;
    border: none;
    border-radius: 12px;
    background: transparent;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition:
      transform 140ms var(--ease-tactile),
      background-color 140ms ease;
  }

  .sort-morph-item.is-active {
    font-weight: 700;
    background-color: var(--accent-soft);
  }

  .sort-morph-item:active {
    transform: scale3d(0.95, 0.95, 1);
    background-color: var(--accent-soft);
  }

  .sort-morph-divider {
    height: 1px;
    margin: 4px 10px;
    flex-shrink: 0;
    background-color: var(--divider);
  }

  .sort-morph-trigger {
    position: absolute;
    left: 0;
    top: 0;
    z-index: 30;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 12px;
    white-space: nowrap;
    font-size: 13px;
    pointer-events: none;
    transform-origin: center center;
    will-change: transform, opacity;
  }

  .sort-morph-hit {
    position: absolute;
    z-index: 35;
    border: none;
    border-radius: 9999px;
    background: transparent;
    cursor: pointer;
    pointer-events: auto;
    padding: 0;
  }
</style>
