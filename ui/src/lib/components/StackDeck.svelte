<script lang="ts">
  import { BookOpen } from "lucide-svelte";
  import { onDestroy } from "svelte";
  import { imgProxyUrl } from "../api";
  import type { RandomMangaItem } from "../depthCarouselMath";
  import { prefersReducedMotion } from "../motion";
  import {
    canDriveDeck,
    DECK_DRAG_UNIT_PX,
    DECK_SNAP_EASE_POWER,
    DECK_SPIN_DURATION_MS,
    DECK_SPIN_EASE_POWER,
    DECK_TAP_DURATION_MS,
    easeOutPower,
    getDeckCardStyle,
    getDeckDistance,
    getNextAnchor,
    getReleaseMotion,
    getSpinTarget,
    pickWinnerIndex,
    wrapIndex,
  } from "../stackDeckMath";
  import { randomMangaStore } from "../stores/randomManga.svelte";
  import { TOUCH_SLOP_PX } from "../touchGuard";

  interface Props {
    items: RandomMangaItem[];
    onActiveChange: (index: number) => void;
    onSpinningChange: (isSpinning: boolean) => void;
    onPicked: (id: number) => void;
  }

  interface DragState {
    pointerId: number;
    startX: number;
    lastX: number;
    lastTime: number;
    velocity: number;
    hasMoved: boolean;
    tappedIndex: number | null;
  }

  let { items, onActiveChange, onSpinningChange, onPicked }: Props = $props();

  let stageEl = $state<HTMLDivElement | null>(null);
  let cardWidth = $state(0);
  let position = $state(0);
  let anchor = $state(0);
  let activeIndex = $state(0);
  let coverErrorMap = $state<Record<number, boolean>>({});
  let frameId = 0;
  let dragRafId = 0;
  let pendingDragDelta = 0;
  let spinning = false;
  let dragState: DragState | null = null;
  let lastPoolKey: string | null = null;

  const poolKey = $derived(items.map((item) => item.id).join(","));

  function setSpinning(next: boolean) {
    if (spinning === next) return;
    spinning = next;
    onSpinningChange(next);
  }

  function updateAnchorAndNotify(size: number) {
    if (size <= 0) return;
    anchor = getNextAnchor(position, anchor);
    const nextActive = wrapIndex(anchor, size);
    if (nextActive !== activeIndex) {
      activeIndex = nextActive;
      onActiveChange(nextActive);
    }
  }

  function flushPendingDrag() {
    if (dragRafId !== 0) {
      cancelAnimationFrame(dragRafId);
      dragRafId = 0;
    }
    if (pendingDragDelta !== 0) {
      position += pendingDragDelta;
      pendingDragDelta = 0;
      updateAnchorAndNotify(items.length);
    }
  }

  function stopMotion(): boolean {
    const wasMoving = frameId !== 0;
    if (frameId !== 0) {
      cancelAnimationFrame(frameId);
      frameId = 0;
    }
    if (dragRafId !== 0) {
      cancelAnimationFrame(dragRafId);
      dragRafId = 0;
    }
    pendingDragDelta = 0;
    if (spinning) {
      setSpinning(false);
    }
    return wasMoving;
  }

  function randomUnit(): number {
    if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
      const buf = new Uint32Array(1);
      crypto.getRandomValues(buf);
      return buf[0] / 4294967296;
    }
    return Math.random();
  }

  function animateTo(target: number, durationMs: number, isRandom: boolean) {
    stopMotion();
    const size = items.length;
    if (size === 0) return;

    const effectiveDuration = prefersReducedMotion() ? 0 : durationMs;
    if (isRandom) {
      setSpinning(true);
    }

    if (effectiveDuration <= 0) {
      position = wrapIndex(target, size);
      anchor = position;
      const nextActive = wrapIndex(anchor, size);
      activeIndex = nextActive;
      onActiveChange(nextActive);
      if (isRandom) {
        setSpinning(false);
        const winner = items[nextActive];
        if (winner) onPicked(winner.id);
      }
      return;
    }

    const origin = position;
    const startTime = performance.now();
    const power = isRandom ? DECK_SPIN_EASE_POWER : DECK_SNAP_EASE_POWER;

    const step = (now: number) => {
      const progress = Math.min(1, Math.max(0, (now - startTime) / effectiveDuration));
      position = origin + (target - origin) * easeOutPower(progress, power);
      updateAnchorAndNotify(items.length);
      if (progress < 1) {
        frameId = requestAnimationFrame(step);
        return;
      }
      frameId = 0;
      const finalSize = items.length;
      if (finalSize === 0) {
        setSpinning(false);
        return;
      }
      position = wrapIndex(target, finalSize);
      anchor = position;
      const finalActive = wrapIndex(anchor, finalSize);
      activeIndex = finalActive;
      onActiveChange(finalActive);
      if (isRandom) {
        setSpinning(false);
        const winner = items[finalActive];
        if (winner) onPicked(winner.id);
      }
    };

    frameId = requestAnimationFrame(step);
  }

  export function spin(): void {
    const size = items.length;
    if (!canDriveDeck(size)) return;
    const ids = items.map((item) => item.id);
    const winnerIndex = pickWinnerIndex(ids, randomMangaStore.recentIds, randomUnit);
    if (winnerIndex < 0) return;
    const target = getSpinTarget(position, winnerIndex, size);
    animateTo(target, DECK_SPIN_DURATION_MS, true);
  }

  $effect(() => {
    const currentKey = poolKey;
    const size = items.length;
    if (lastPoolKey === currentKey) {
      if (size === 0) stopMotion();
      return;
    }
    lastPoolKey = currentKey;
    stopMotion();
    dragState = null;
    position = 0;
    anchor = 0;
    activeIndex = 0;
    onActiveChange(0);
  });

  onDestroy(() => {
    stopMotion();
    dragState = null;
  });

  function onPointerDown(event: PointerEvent) {
    event.stopPropagation();
    if (!canDriveDeck(items.length) || !event.isPrimary) return;
    if (event.pointerType === "mouse" && event.button !== 0) return;

    const wasMoving = stopMotion();
    try {
      stageEl?.setPointerCapture(event.pointerId);
    } catch {
    }
    const cardEl = wasMoving
      ? null
      : (event.target as HTMLElement | null)?.closest<HTMLElement>("[data-deck-index]");
    const parsedIndex = cardEl ? Number.parseInt(cardEl.dataset.deckIndex ?? "", 10) : Number.NaN;
    dragState = {
      pointerId: event.pointerId,
      startX: event.clientX,
      lastX: event.clientX,
      lastTime: event.timeStamp,
      velocity: 0,
      hasMoved: false,
      tappedIndex: Number.isFinite(parsedIndex) ? parsedIndex : null,
    };
  }

  function onPointerMove(event: PointerEvent) {
    if (!dragState || !event.isPrimary || event.pointerId !== dragState.pointerId) return;
    const delta = (dragState.lastX - event.clientX) / DECK_DRAG_UNIT_PX;
    const elapsed = event.timeStamp - dragState.lastTime;
    if (elapsed > 0) {
      dragState.velocity = dragState.velocity * 0.3 + (delta / elapsed) * 0.7;
    }
    if (Math.abs(event.clientX - dragState.startX) > TOUCH_SLOP_PX) {
      dragState.hasMoved = true;
    }
    dragState.lastX = event.clientX;
    dragState.lastTime = event.timeStamp;
    pendingDragDelta += delta;
    if (dragRafId === 0) {
      if (typeof requestAnimationFrame === "function") {
        dragRafId = requestAnimationFrame(() => {
          dragRafId = 0;
          if (pendingDragDelta !== 0) {
            position += pendingDragDelta;
            pendingDragDelta = 0;
            updateAnchorAndNotify(items.length);
          }
        });
      } else {
        flushPendingDrag();
      }
    }
  }

  function onPointerRelease(event: PointerEvent) {
    if (!dragState || !event.isPrimary || event.pointerId !== dragState.pointerId) return;
    flushPendingDrag();
    const { hasMoved, tappedIndex, lastTime, velocity } = dragState;
    dragState = null;

    if (!canDriveDeck(items.length)) return;

    if (!hasMoved && tappedIndex !== null && event.type === "pointerup") {
      const target = Math.round(position + getDeckDistance(tappedIndex, position, items.length));
      animateTo(target, DECK_TAP_DURATION_MS, false);
      return;
    }

    const speed = event.timeStamp - lastTime > 80 ? 0 : velocity;
    const { target, duration } = getReleaseMotion(position, speed);
    animateTo(target, duration, false);
  }
</script><div
  bind:this={stageEl}
  data-no-touch-guard
  data-no-sheet-drag
  role="region"
  aria-label={items[activeIndex]?.title ?? "Random Manga"}
  class="deck-stage isolate z-0 relative h-[230px] w-full overflow-hidden select-none"
  class:deck-locked={!canDriveDeck(items.length)}
  style="touch-action: none;"
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerRelease}
  onpointercancel={onPointerRelease}
>
  <div bind:clientWidth={cardWidth} class="deck-measure pointer-events-none invisible" aria-hidden="true"></div>

  {#each items as item, index (item.id)}
    {@const cardStyle =
      cardWidth > 0
        ? getDeckCardStyle(index, position, items.length, activeIndex, cardWidth)
        : {
            offset: 0,
            scale: 1,
            blur: index === 0 ? 0 : 2,
            brightness: index === 0 ? 1 : 0.89,
            opacity: index === 0 ? 1 : 0,
            zIndex: index === 0 ? 2000 : 900,
          }}
    <div
      data-deck-index={index}
      class="deck-card overflow-hidden rounded-[18px]"
      style="transform: translate3d({cardStyle.offset}px, 0, 0) scale({cardStyle.scale}); filter: brightness({cardStyle.brightness}) blur({cardStyle.blur}px); opacity: {cardStyle.opacity}; visibility: {cardStyle.opacity > 0 ? 'visible' : 'hidden'}; z-index: {cardStyle.zIndex}; border: 1.5px solid var(--border-strong); background-color: var(--surface-inset);"
    >
      {#if cardStyle.opacity > 0}
        {#if item.cover && !coverErrorMap[item.id]}
          <img
            src={imgProxyUrl(item.cover)}
            alt={item.title}
            draggable="false"
            decoding="async"
            onerror={() => {
              coverErrorMap = { ...coverErrorMap, [item.id]: true };
            }}
            class="pointer-events-none h-full w-full object-cover"
          />
        {:else}
          <div class="pointer-events-none flex h-full w-full items-center justify-center" style="color: var(--text-muted);">
            <BookOpen size={30} strokeWidth={1.5} class="opacity-55" />
          </div>
        {/if}
      {/if}
    </div>
  {/each}
</div>
<style>
  .deck-stage {
    cursor: grab;
    -webkit-user-select: none;
    user-select: none;
  }
  .deck-stage:active {
    cursor: grabbing;
  }
  .deck-locked,
  .deck-locked:active {
    cursor: default;
  }
  .deck-measure,
  .deck-card {
    position: absolute;
    left: 50%;
    top: 15px;
    width: min(150px, 42vw);
    height: 200px;
    margin-left: calc(min(150px, 42vw) / -2);
  }
  .deck-card {
    will-change: transform, opacity;
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.35);
  }
</style>
