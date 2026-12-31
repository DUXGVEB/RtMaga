<script lang="ts">
  import { flushSync, onDestroy } from "svelte";
  import { prefersReducedMotion } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import { TOUCH_SLOP_PX } from "../touchGuard";
  import {
    applyTiltPointer,
    createTiltSpringState,
    getTiltCss,
    setTiltPressing,
    stepTiltSpring,
    TILT_HOLD_MS,
  } from "./touchTilt";
  import {
    createDefaultFlexCardLayout,
    formatRatingFromInlineEdit,
    normalizeFlexCardTags,
    splitRatingForInlineEdit,
    type FlexCardData,
    type FlexCardHotspot,
    type FlexCardInlineField,
    type FlexCardLayout,
    type FlexCardMode,
    type FlexCardMovableSpot,
    type FlexCardVisibility,
  } from "./types";

  interface Props {
    data: FlexCardData;
    mode?: FlexCardMode;
    qrSvg?: string;
    interactive?: boolean;
    activeSpot?: FlexCardHotspot | null;
    editingField?: FlexCardInlineField | null;
    visibility?: Partial<FlexCardVisibility>;
    layout?: FlexCardLayout;
    layoutEditMode?: boolean;
    onDataChange?: (next: FlexCardData) => void;
    onSpotClick?: (spot: FlexCardHotspot) => void;
    onCoverTap?: () => void;
    onLayoutChange?: (next: FlexCardLayout) => void;
    onQrClick?: () => void;
  }

  const MOVABLE_SPOTS = new Set<FlexCardHotspot>([
    "genre",
    "meta",
    "title",
    "author",
    "tags",
    "desc",
    "stats",
    "foot",
  ]);

  let {
    data,
    mode = "light",
    qrSvg = "",
    interactive = false,
    activeSpot = null,
    editingField = $bindable<FlexCardInlineField | null>(null),
    visibility = {},
    layout = createDefaultFlexCardLayout(),
    layoutEditMode = false,
    onDataChange,
    onSpotClick,
    onCoverTap,
    onLayoutChange,
    onQrClick,
  }: Props = $props();

  const t = $derived(settingsStore.t);

  const showCover = $derived(visibility.cover !== false);
  const showGenre = $derived(visibility.genre !== false);
  const showTags = $derived(visibility.tags !== false);
  const showDesc = $derived(visibility.desc !== false);
  const showStats = $derived(visibility.stats !== false);
  const showQr = $derived(visibility.qr !== false);
  const showProgress = $derived(visibility.progress !== false);

  const initials = $derived(
    (data.title.match(/\p{L}+/gu) ?? ["T"])
      .slice(0, 2)
      .map((w) => w[0].toUpperCase())
      .join("")
  );
  const progress = $derived(Math.min(100, Math.max(0, data.progress ?? 0)));
  const effectiveCover = $derived(showCover ? data.cover : undefined);
  const normalizedTags = $derived(normalizeFlexCardTags(data.tags));
  const displayGenre = $derived(
    data.genre.split(/[,;、，；|]/)[0]?.trim() || normalizedTags[0] || "Manga"
  );
  const shownTags = $derived(normalizedTags.slice(0, 3));
  const moreCount = $derived(Math.max(0, normalizedTags.length - 3));
  const displayUrl = $derived(data.url.replace(/^https?:\/\//, ""));

  let hitAreaEl = $state<HTMLDivElement | null>(null);
  let tiltShellEl = $state<HTMLDivElement | null>(null);
  let borderLightEl = $state<HTMLDivElement | null>(null);
  let cardGlareEl = $state<HTMLDivElement | null>(null);
  let coverEl = $state<HTMLDivElement | null>(null);
  let progEl = $state<HTMLDivElement | null>(null);
  let inlineInputEl = $state<HTMLInputElement | HTMLTextAreaElement | null>(null);
  let draftTags = $state("");
  let draftRating = $state("");
  let ratingPrefix = $state("★");

  const tiltState = createTiltSpringState();
  let holdTimer: ReturnType<typeof setTimeout> | null = null;
  let tiltRafId = 0;
  let activePointerId: number | null = null;
  let pointerStartX = 0;
  let pointerStartY = 0;
  let pointerLastX = 0;
  let pointerLastY = 0;
  let pointerSpot: FlexCardHotspot | null = null;
  let pointerField: FlexCardInlineField | null = null;
  let pointerMoved = false;
  let progressScrubbing = false;
  let tilting = $state(false);
  let dragStartCoverX = 50;
  let dragStartCoverY = 50;
  let dragStartOffX = 0;
  let dragStartOffY = 0;
  let dragEditingSpot = $state<FlexCardHotspot | null>(null);
  let cachedHitRect: DOMRect | null = null;
  let cachedCoverRect: DOMRect | null = null;
  let cachedProgRect: DOMRect | null = null;

  function clamp(val: number, min: number, max: number): number {
    return Math.max(min, Math.min(max, val));
  }

  function offsetStyle(spot: FlexCardMovableSpot): string {
    const off = layout.offsets[spot];
    if (!off || (off.x === 0 && off.y === 0)) return "";
    return `transform: translate(${off.x}cqw, ${off.y}cqw);`;
  }

  function patchData(patch: Partial<FlexCardData>) {
    onDataChange?.({ ...data, ...patch });
  }

  function startInlineEdit(field: FlexCardInlineField) {
    if (!interactive || layoutEditMode || !onDataChange) return;
    if (editingField !== null && editingField !== field) {
      commitInlineEdit(editingField);
    }
    if (field === "tags") {
      draftTags = normalizeFlexCardTags(data.tags).join(", ");
    } else if (field === "rating") {
      const split = splitRatingForInlineEdit(data.rating);
      ratingPrefix = split.prefix;
      draftRating = split.value;
    }
    flushSync(() => {
      editingField = field;
    });
    const el = inlineInputEl;
    if (el) {
      el.focus({ preventScroll: true });
      const pos = el.value.length;
      try {
        el.setSelectionRange(pos, pos);
      } catch {
      }
    }
  }

  function commitInlineEdit(field: FlexCardInlineField) {
    if (field === "tags") {
      patchData({
        tags: normalizeFlexCardTags([draftTags]),
      });
    } else if (field === "rating") {
      patchData({ rating: formatRatingFromInlineEdit(ratingPrefix, draftRating) });
    }
    if (editingField === field) {
      editingField = null;
    }
  }

  function handleInlineBlur(event: FocusEvent, field: FlexCardInlineField) {
    if (editingField !== field) return;
    if (resolveInlineField(event.relatedTarget) === field) {
      inlineInputEl?.focus({ preventScroll: true });
      return;
    }
    commitInlineEdit(field);
  }

  function onHitMouseDown(event: MouseEvent) {
    if (!interactive || layoutEditMode || editingField === null) return;
    const targetEl = event.target as HTMLElement | null;
    if (targetEl?.closest("[data-flex-inline-input]")) return;
    if (resolveInlineField(event.target) === editingField) {
      event.preventDefault();
    }
  }

  $effect(() => {
    const el = hitAreaEl;
    if (!el || !interactive) return;
    el.addEventListener("mousedown", onHitMouseDown);
    return () => {
      el.removeEventListener("mousedown", onHitMouseDown);
    };
  });

  function handleInlineKeydown(e: KeyboardEvent, field: FlexCardInlineField, multiline = false) {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      commitInlineEdit(field);
      return;
    }
    if (!multiline && e.key === "Enter") {
      e.preventDefault();
      if (e.isComposing || e.keyCode === 229) return;
      commitInlineEdit(field);
    }
  }

  function updateProgressFromClientX(clientX: number) {
    if (!progEl || !onDataChange) return;
    const rect = cachedProgRect ?? progEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = Math.round(clamp(((clientX - rect.left) / rect.width) * 100, 0, 100));
    patchData({ progress: pct });
  }

  function applyTiltDom() {
    if (!tiltShellEl || !borderLightEl || !cardGlareEl) return;
    const css = getTiltCss(tiltState);
    tiltShellEl.style.transform = css.transform;
    borderLightEl.style.opacity = css.borderOpacity;
    cardGlareEl.style.opacity = css.borderOpacity;
    cardGlareEl.style.transform = css.glareTransform;
  }

  function resetTiltDom() {
    if (tiltShellEl) {
      tiltShellEl.style.transform = "";
    }
    if (borderLightEl) {
      borderLightEl.style.opacity = "0";
    }
    if (cardGlareEl) {
      cardGlareEl.style.opacity = "0";
      cardGlareEl.style.transform = "";
    }
  }

  function stopTiltRaf() {
    if (tiltRafId !== 0) {
      cancelAnimationFrame(tiltRafId);
      tiltRafId = 0;
    }
  }

  function ensureTiltLoop() {
    if (tiltRafId !== 0) return;
    const tick = () => {
      const active = stepTiltSpring(tiltState);
      if (active) {
        applyTiltDom();
        tiltRafId = requestAnimationFrame(tick);
        return;
      }
      tiltRafId = 0;
      resetTiltDom();
    };
    tiltRafId = requestAnimationFrame(tick);
  }

  function clearHoldTimer() {
    if (holdTimer !== null) {
      clearTimeout(holdTimer);
      holdTimer = null;
    }
  }

  function beginTilt(pointerId: number) {
    if (tilting || !hitAreaEl || prefersReducedMotion()) return;
    if (editingField !== null) {
      commitInlineEdit(editingField);
    }
    tilting = true;
    try {
      hitAreaEl.setPointerCapture(pointerId);
    } catch {
    }
    cachedHitRect = hitAreaEl.getBoundingClientRect();
    setTiltPressing(tiltState, true);
    applyTiltPointer(
      tiltState,
      pointerLastX - cachedHitRect.left,
      pointerLastY - cachedHitRect.top,
      cachedHitRect.width,
      cachedHitRect.height
    );
    ensureTiltLoop();
  }

  function resolveSpot(target: EventTarget | null): FlexCardHotspot | null {
    const el = (target as HTMLElement | null)?.closest<HTMLElement>("[data-flex-spot]");
    const raw = el?.dataset.flexSpot;
    return (raw as FlexCardHotspot | undefined) ?? null;
  }

  function resolveInlineField(target: EventTarget | null): FlexCardInlineField | null {
    const el = (target as HTMLElement | null)?.closest<HTMLElement>("[data-flex-field]");
    const raw = el?.dataset.flexField;
    return (raw as FlexCardInlineField | undefined) ?? null;
  }

  function onHitPointerDown(event: PointerEvent) {
    if (!interactive || !event.isPrimary) return;
    if (event.pointerType === "mouse" && event.button !== 0) return;
    const targetEl = event.target as HTMLElement | null;
    if (targetEl?.closest("[data-flex-inline-input]")) return;
    if (targetEl?.closest("[data-flex-qr]")) return;

    clearHoldTimer();
    activePointerId = event.pointerId;
    pointerStartX = event.clientX;
    pointerStartY = event.clientY;
    pointerLastX = event.clientX;
    pointerLastY = event.clientY;
    pointerMoved = false;
    progressScrubbing = false;
    pointerSpot = resolveSpot(event.target);
    pointerField = resolveInlineField(event.target);
    dragEditingSpot = null;

    if (!layoutEditMode && editingField !== null && pointerField) {
      event.preventDefault();
    }

    if (!layoutEditMode && pointerSpot === "progress" && onDataChange) {
      if (editingField !== null) {
        commitInlineEdit(editingField);
      }
      progressScrubbing = true;
      cachedProgRect = progEl?.getBoundingClientRect() ?? null;
      try {
        hitAreaEl?.setPointerCapture(event.pointerId);
      } catch {
      }
      updateProgressFromClientX(event.clientX);
      return;
    }

    if (layoutEditMode) {
      if (pointerSpot) {
        dragEditingSpot = pointerSpot;
        dragStartCoverX = layout.coverX;
        dragStartCoverY = layout.coverY;
        cachedHitRect = hitAreaEl?.getBoundingClientRect() ?? null;
        cachedCoverRect = coverEl?.getBoundingClientRect() ?? null;
        if (MOVABLE_SPOTS.has(pointerSpot)) {
          const cur = layout.offsets[pointerSpot as FlexCardMovableSpot];
          dragStartOffX = cur?.x ?? 0;
          dragStartOffY = cur?.y ?? 0;
        }
        try {
          hitAreaEl?.setPointerCapture(event.pointerId);
        } catch {
        }
      }
      return;
    }

    if (!prefersReducedMotion()) {
      holdTimer = setTimeout(() => {
        holdTimer = null;
        if (activePointerId !== event.pointerId || pointerMoved || !hitAreaEl) return;
        beginTilt(event.pointerId);
      }, TILT_HOLD_MS);
    }
  }

  function onHitPointerMove(event: PointerEvent) {
    if (!interactive || !event.isPrimary || activePointerId !== event.pointerId) return;
    pointerLastX = event.clientX;
    pointerLastY = event.clientY;

    if (progressScrubbing) {
      pointerMoved = true;
      updateProgressFromClientX(event.clientX);
      return;
    }

    const dx = event.clientX - pointerStartX;
    const dy = event.clientY - pointerStartY;
    const dist = Math.hypot(dx, dy);

    if (layoutEditMode && dragEditingSpot && onLayoutChange && hitAreaEl) {
      if (dist > 3) pointerMoved = true;
      if (!pointerMoved) return;
      if (dragEditingSpot === "cover" && coverEl) {
        const crect = cachedCoverRect ?? coverEl.getBoundingClientRect();
        if (crect.width > 0 && crect.height > 0) {
          onLayoutChange({
            ...layout,
            coverX: clamp(dragStartCoverX - (dx / crect.width) * 100, 0, 100),
            coverY: clamp(dragStartCoverY - (dy / crect.height) * 100, 0, 100),
          });
        }
        return;
      }
      if (MOVABLE_SPOTS.has(dragEditingSpot)) {
        const rect = cachedHitRect ?? hitAreaEl.getBoundingClientRect();
        const cqwPx = rect.width / 100;
        if (cqwPx > 0) {
          const spot = dragEditingSpot as FlexCardMovableSpot;
          const rawX = Math.round(clamp(dragStartOffX + dx / cqwPx, -28, 28) * 10) / 10;
          const rawY = Math.round(clamp(dragStartOffY + dy / cqwPx, -28, 28) * 10) / 10;
          onLayoutChange({
            ...layout,
            offsets: {
              ...layout.offsets,
              [spot]: {
                x: Math.abs(rawX) < 1 ? 0 : rawX,
                y: Math.abs(rawY) < 1 ? 0 : rawY,
              },
            },
          });
        }
      }
      return;
    }

    if (tilting && hitAreaEl) {
      const rect = cachedHitRect ?? hitAreaEl.getBoundingClientRect();
      applyTiltPointer(tiltState, event.clientX - rect.left, event.clientY - rect.top, rect.width, rect.height);
      return;
    }

    if (dist > TOUCH_SLOP_PX) {
      pointerMoved = true;
      clearHoldTimer();
      beginTilt(event.pointerId);
    }
  }

  function finishPointer(eventType: "up" | "cancel" | "blur", pointerId?: number) {
    if (activePointerId === null) return;
    if (pointerId !== undefined && activePointerId !== pointerId) return;

    const wasTilting = tilting;
    const wasMoved = pointerMoved;
    const wasProgress = progressScrubbing;
    const spot = pointerSpot;
    const field = pointerField;

    clearHoldTimer();
    activePointerId = null;
    pointerSpot = null;
    pointerField = null;
    pointerMoved = false;
    progressScrubbing = false;
    dragEditingSpot = null;
    cachedHitRect = null;
    cachedCoverRect = null;
    cachedProgRect = null;

    if (wasProgress) return;

    if (wasTilting) {
      tilting = false;
      setTiltPressing(tiltState, false);
      ensureTiltLoop();
      return;
    }

    if (eventType !== "up" || wasMoved) return;

    if (layoutEditMode && spot !== "cover") return;
    if (layoutEditMode) {
      if (spot === "cover" && onCoverTap) onCoverTap();
      return;
    }

    if (field && onDataChange) {
      startInlineEdit(field);
      return;
    }

    if (editingField !== null) {
      commitInlineEdit(editingField);
      return;
    }

    if (spot === "cover" && onCoverTap) {
      onCoverTap();
      return;
    }

    if (spot) {
      onSpotClick?.(spot);
    }
  }

  function handleFieldKeydown(e: KeyboardEvent, field: FlexCardInlineField) {
    if (!interactive || layoutEditMode || (e.key !== "Enter" && e.key !== " ")) return;
    if (editingField === field) return;
    e.preventDefault();
    startInlineEdit(field);
  }

  function handleCoverKeydown(e: KeyboardEvent) {
    if (!interactive || (e.key !== "Enter" && e.key !== " ")) return;
    e.preventDefault();
    onCoverTap?.();
  }

  function handleWindowBlur() {
    finishPointer("blur");
  }

  function handleQrPress(e: Event) {
    e.stopPropagation();
    if (layoutEditMode) return;
    if (onQrClick) {
      onQrClick();
      return;
    }
    if (interactive && onDataChange) {
      startInlineEdit("url");
    } else if (interactive) {
      onSpotClick?.("foot");
    }
  }

  onDestroy(() => {
    clearHoldTimer();
    stopTiltRaf();
  });
</script><svelte:window onblur={handleWindowBlur} />

<div
  bind:this={hitAreaEl}
  data-no-touch-guard
  role="application"
  aria-label="FlexCard"
  class="card-hit-area"
  class:is-interactive={interactive}
  class:is-pressing={tilting}
  onpointerdown={onHitPointerDown}
  onpointermove={onHitPointerMove}
  onpointerup={(e) => finishPointer("up", e.pointerId)}
  onpointercancel={(e) => finishPointer("cancel", e.pointerId)}
>
  <div bind:this={tiltShellEl} class="tilt-shell" class:tilt-active={tilting}>
    <article
      class="fc {mode}"
      class:has={!!effectiveCover}
      class:cover-right={layout.coverSide === "right"}
      class:layout-edit={layoutEditMode}
    >
      <div class="bg">
        {#if effectiveCover}
          <img src={effectiveCover} alt="" decoding="async" draggable="false" class="bg-img" />
        {/if}
      </div>

      <div
        bind:this={coverEl}
        data-flex-spot="cover"
        class="cover"
        class:spot={interactive}
        class:spot-active={interactive && (activeSpot === "cover" || (layoutEditMode && dragEditingSpot === "cover"))}
        class:edit-outline={layoutEditMode}
        role="button"
        tabindex={interactive ? 0 : -1}
        onkeydown={handleCoverKeydown}
      >
        {#if effectiveCover}
          <img
            src={effectiveCover}
            alt=""
            decoding="async"
            draggable="false"
            class="cover-img"
            style="object-position: {layout.coverX}% {layout.coverY}%; transform: scale({layout.coverScale});"
          />
        {/if}
        {#if showGenre}
          <span
            data-flex-spot="genre"
            data-flex-field="genre"
            class="pill"
            class:spot={interactive}
            class:spot-active={interactive && (editingField === "genre" || activeSpot === "genre" || (layoutEditMode && dragEditingSpot === "genre"))}
            class:edit-outline={layoutEditMode}
            style={offsetStyle("genre")}
            role="button"
            tabindex={interactive && editingField !== "genre" ? 0 : undefined}
            onkeydown={(e) => handleFieldKeydown(e, "genre")}
          >
            {#if editingField === "genre"}
              <input
                bind:this={inlineInputEl}
                data-flex-inline-input
                type="text"
                value={data.genre}
                oninput={(e) => patchData({ genre: e.currentTarget.value })}
                onblur={(e) => handleInlineBlur(e, "genre")}
                onkeydown={(e) => handleInlineKeydown(e, "genre")}
                aria-label={t.flexCardSpotGenre}
                class="inline-input inline-input-pill"
                style="width: {Math.max(4, Math.min(18, (data.genre || '').length + 1))}ch;"
              />
            {:else}
              {displayGenre}
            {/if}
          </span>
        {/if}
        <span class="ini">{initials}</span>
      </div>

      <div class="panel">
        <div class="top">
          <div
            data-flex-spot="meta"
            class="meta"
            class:spot={interactive && layoutEditMode}
            class:spot-active={interactive && (activeSpot === "meta" || (layoutEditMode && dragEditingSpot === "meta"))}
            class:edit-outline={layoutEditMode}
            style={offsetStyle("meta")}
          >
            <span
              data-flex-field="source"
              class="meta-slot"
              class:spot={interactive}
              class:spot-active={interactive && editingField === "source"}
              role="button"
              tabindex={interactive && editingField !== "source" ? 0 : undefined}
              onkeydown={(e) => handleFieldKeydown(e, "source")}
            >
              {#if editingField === "source"}
                <input
                  bind:this={inlineInputEl}
                  data-flex-inline-input
                  type="text"
                  value={data.source}
                  oninput={(e) => patchData({ source: e.currentTarget.value })}
                  onblur={(e) => handleInlineBlur(e, "source")}
                  onkeydown={(e) => handleInlineKeydown(e, "source")}
                  aria-label={t.flexCardSourcePlaceholder}
                  class="inline-input"
                />
              {:else}
                {data.source || t.flexCardSourcePlaceholder}
              {/if}
            </span>
            <span
              data-flex-field="status"
              class="meta-slot meta-slot-right"
              class:spot={interactive}
              class:spot-active={interactive && editingField === "status"}
              role="button"
              tabindex={interactive && editingField !== "status" ? 0 : undefined}
              onkeydown={(e) => handleFieldKeydown(e, "status")}
            >
              {#if editingField === "status"}
                <input
                  bind:this={inlineInputEl}
                  data-flex-inline-input
                  type="text"
                  value={data.status}
                  oninput={(e) => patchData({ status: e.currentTarget.value })}
                  onblur={(e) => handleInlineBlur(e, "status")}
                  onkeydown={(e) => handleInlineKeydown(e, "status")}
                  aria-label={t.flexCardStatusPlaceholder}
                  class="inline-input inline-input-right"
                />
              {:else}
                {data.status || t.flexCardStatusPlaceholder}
              {/if}
            </span>
          </div>

          <div
            data-flex-spot="title"
            data-flex-field="title"
            class="title"
            class:title-editing={editingField === "title"}
            class:spot={interactive}
            class:spot-active={interactive && (editingField === "title" || activeSpot === "title" || (layoutEditMode && dragEditingSpot === "title"))}
            class:edit-outline={layoutEditMode}
            style={offsetStyle("title")}
            role="button"
            tabindex={interactive && editingField !== "title" ? 0 : undefined}
            onkeydown={(e) => handleFieldKeydown(e, "title")}
          >
            {#if editingField === "title"}
              <textarea
                bind:this={inlineInputEl}
                data-flex-inline-input
                rows={2}
                value={data.title}
                oninput={(e) => patchData({ title: e.currentTarget.value })}
                onblur={(e) => handleInlineBlur(e, "title")}
                onkeydown={(e) => handleInlineKeydown(e, "title")}
                aria-label={t.flexCardSpotTitle}
                class="inline-textarea"
              ></textarea>
            {:else}
              {data.title}
            {/if}
          </div>

          <div
            data-flex-spot="author"
            data-flex-field="author"
            class="author"
            class:spot={interactive}
            class:spot-active={interactive && (editingField === "author" || activeSpot === "author" || (layoutEditMode && dragEditingSpot === "author"))}
            class:edit-outline={layoutEditMode}
            style={offsetStyle("author")}
            role="button"
            tabindex={interactive && editingField !== "author" ? 0 : undefined}
            onkeydown={(e) => handleFieldKeydown(e, "author")}
          >
            {#if editingField === "author"}
              <span class="inline-author-row">
                <span class="inline-author-label">{t.flexCardAuthorLabel}</span>
                <input
                  bind:this={inlineInputEl}
                  data-flex-inline-input
                  type="text"
                  value={data.author}
                  oninput={(e) => patchData({ author: e.currentTarget.value })}
                  onblur={(e) => handleInlineBlur(e, "author")}
                  onkeydown={(e) => handleInlineKeydown(e, "author")}
                  aria-label={t.flexCardAuthorLabel}
                  class="inline-input inline-author-input"
                />
              </span>
            {:else}
              {t.flexCardAuthorLabel} <b>{data.author || "—"}</b>
            {/if}
          </div>

          {#if showTags}
            <div
              data-flex-spot="tags"
              data-flex-field="tags"
              class="tags"
              class:tags-editing={editingField === "tags"}
              class:spot={interactive}
              class:spot-active={interactive && (editingField === "tags" || activeSpot === "tags" || (layoutEditMode && dragEditingSpot === "tags"))}
              class:edit-outline={layoutEditMode}
              style={offsetStyle("tags")}
              role="button"
              tabindex={interactive && editingField !== "tags" ? 0 : undefined}
              onkeydown={(e) => handleFieldKeydown(e, "tags")}
            >
              {#if editingField === "tags"}
                <textarea
                  bind:this={inlineInputEl}
                  data-flex-inline-input
                  rows={2}
                  bind:value={draftTags}
                  onblur={(e) => handleInlineBlur(e, "tags")}
                  onkeydown={(e) => handleInlineKeydown(e, "tags")}
                  aria-label={t.flexCardSpotTags}
                  class="inline-textarea inline-tags-input"
                ></textarea>
              {:else}
                {#each shownTags as tag (tag)}<span class="tag">{tag}</span>{/each}
                {#if moreCount > 0}<span class="tag more">+{moreCount}</span>{/if}
              {/if}
            </div>
          {/if}
        </div>

        <div class="bottom">
          {#if showDesc}
            <div
              data-flex-spot="desc"
              data-flex-field="desc"
              class="desc"
              class:spot={interactive}
              class:spot-active={interactive && (editingField === "desc" || activeSpot === "desc" || (layoutEditMode && dragEditingSpot === "desc"))}
              class:edit-outline={layoutEditMode}
              style={offsetStyle("desc")}
              role="button"
              tabindex={interactive && editingField !== "desc" ? 0 : undefined}
              onkeydown={(e) => handleFieldKeydown(e, "desc")}
            >
              {#if editingField === "desc"}
                <textarea
                  bind:this={inlineInputEl}
                  data-flex-inline-input
                  value={data.description}
                  oninput={(e) => patchData({ description: e.currentTarget.value })}
                  onblur={(e) => handleInlineBlur(e, "desc")}
                  onkeydown={(e) => handleInlineKeydown(e, "desc", true)}
                  aria-label={t.flexCardSpotDesc}
                  class="inline-textarea inline-textarea-desc desc-text-edit"
                ></textarea>
              {:else}
                <span class="desc-text">{data.description || " "}</span>
              {/if}
            </div>
          {/if}

          {#if showStats}
            <div
              data-flex-spot="stats"
              class="stats"
              class:spot={interactive && layoutEditMode}
              class:spot-active={interactive && (activeSpot === "stats" || (layoutEditMode && dragEditingSpot === "stats"))}
              class:edit-outline={layoutEditMode}
              style={offsetStyle("stats")}
            >
              <div
                data-flex-field="chapters"
                class:spot={interactive}
                role="button"
                tabindex={interactive && editingField !== "chapters" ? 0 : undefined}
                onkeydown={(e) => handleFieldKeydown(e, "chapters")}
              >
                {#if editingField === "chapters"}
                  <b class="stat-value-active">
                    <input
                      bind:this={inlineInputEl}
                      data-flex-inline-input
                      type="text"
                      inputmode="numeric"
                      value={String(data.chapters)}
                      oninput={(e) => patchData({ chapters: e.currentTarget.value })}
                      onblur={(e) => handleInlineBlur(e, "chapters")}
                      onkeydown={(e) => handleInlineKeydown(e, "chapters")}
                      aria-label={t.flexCardChaptersLabel}
                      class="inline-input"
                    />
                  </b>
                {:else}
                  <b>{data.chapters}</b>
                {/if}
                <span>{t.flexCardChaptersLabel}</span>
              </div>

              <div
                data-flex-field="rating"
                class="stat-rating"
                class:spot={interactive}
                role="button"
                tabindex={interactive && editingField !== "rating" ? 0 : undefined}
                onkeydown={(e) => handleFieldKeydown(e, "rating")}
              >
                {#if editingField === "rating"}
                  <b class="inline-rating-row stat-value-active">
                    <span class="inline-rating-star">{ratingPrefix}</span>
                    <input
                      bind:this={inlineInputEl}
                      data-flex-inline-input
                      type="text"
                      inputmode="decimal"
                      bind:value={draftRating}
                      oninput={() =>
                        patchData({
                          rating: formatRatingFromInlineEdit(ratingPrefix, draftRating),
                        })}
                      onblur={(e) => handleInlineBlur(e, "rating")}
                      onkeydown={(e) => handleInlineKeydown(e, "rating")}
                      aria-label={t.flexCardRatingLabel}
                      class="inline-input"
                    />
                  </b>
                {:else}
                  <b>{data.rating}</b>
                {/if}
                <span>{t.flexCardRatingLabel}</span>
              </div>

              <div
                data-flex-field="views"
                class:spot={interactive}
                role="button"
                tabindex={interactive && editingField !== "views" ? 0 : undefined}
                onkeydown={(e) => handleFieldKeydown(e, "views")}
              >
                {#if editingField === "views"}
                  <b class="stat-value-active">
                    <input
                      bind:this={inlineInputEl}
                      data-flex-inline-input
                      type="text"
                      inputmode="numeric"
                      value={String(data.views)}
                      oninput={(e) => patchData({ views: e.currentTarget.value })}
                      onblur={(e) => handleInlineBlur(e, "views")}
                      onkeydown={(e) => handleInlineKeydown(e, "views")}
                      aria-label={t.flexCardViewsLabel}
                      class="inline-input"
                    />
                  </b>
                {:else}
                  <b>{data.views}</b>
                {/if}
                <span>{t.flexCardViewsLabel}</span>
              </div>
            </div>
          {/if}

          <div
            data-flex-spot="foot"
            class="foot"
            class:spot={interactive && layoutEditMode}
            class:spot-active={interactive && (activeSpot === "foot" || (layoutEditMode && dragEditingSpot === "foot"))}
            class:edit-outline={layoutEditMode}
            style={offsetStyle("foot")}
          >
            {#if showQr}
              <button
                type="button"
                data-flex-qr
                class="qr"
                aria-label="QR"
                onclick={handleQrPress}
              >
                {@html qrSvg}
              </button>
            {/if}
            <div
              data-flex-field="url"
              class="link"
              class:link-no-qr={!showQr}
              class:spot={interactive}
              class:spot-active={interactive && editingField === "url"}
              role="button"
              tabindex={interactive && editingField !== "url" ? 0 : undefined}
              onkeydown={(e) => handleFieldKeydown(e, "url")}
            >
              {#if showQr}<b>{t.flexCardScanToRead}</b>{/if}
              {#if editingField === "url"}
                <input
                  bind:this={inlineInputEl}
                  data-flex-inline-input
                  type="url"
                  value={data.url}
                  oninput={(e) => patchData({ url: e.currentTarget.value })}
                  onblur={(e) => handleInlineBlur(e, "url")}
                  onkeydown={(e) => handleInlineKeydown(e, "url")}
                  aria-label={t.flexCardSpotFooter}
                  class="inline-input inline-url-input"
                />
              {:else}
                <span>{displayUrl}</span>
              {/if}
            </div>
            <span class="btn">{t.flexCardReadNow}</span>
          </div>
        </div>

        {#if showProgress}
          <div
            bind:this={progEl}
            data-flex-spot="progress"
            class="prog"
            class:spot={interactive}
            class:spot-active={interactive && activeSpot === "progress"}
            role="slider"
            aria-label={t.flexCardSpotProgress}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={progress}
            tabindex={interactive ? 0 : -1}
          >
            <span class="prog-track"><i style="width: {progress}%;"></i></span>
          </div>
        {/if}
      </div>
    </article>

    <div bind:this={borderLightEl} class="border-light-line">
      <div bind:this={cardGlareEl} class="border-light-spot"></div>
    </div>
  </div>
</div>
<style>
  .card-hit-area {
    perspective: 1100px;
    width: 100%;
    max-width: 520px;
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
  }
  .card-hit-area.is-interactive {
    touch-action: none;
    cursor: pointer;
  }
  .card-hit-area.is-pressing {
    cursor: grabbing;
  }

  .tilt-shell {
    position: relative;
    border-radius: 22px;
  }
  .tilt-shell.tilt-active {
    will-change: transform;
  }

  .border-light-line {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    padding: 1.75px;
    overflow: hidden;
    pointer-events: none;
    opacity: 0;
    -webkit-mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    -webkit-mask-composite: xor;
    mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    mask-composite: exclude;
    will-change: opacity;
    z-index: 4;
  }

  .border-light-spot {
    position: absolute;
    top: -50%;
    left: -50%;
    width: 200%;
    height: 200%;
    pointer-events: none;
    opacity: 0;
    background: radial-gradient(
      circle at 50% 50%,
      rgba(255, 255, 255, 0.98) 0%,
      rgba(255, 255, 255, 0.62) 20%,
      rgba(255, 255, 255, 0.14) 40%,
      transparent 56%
    );
    will-change: transform, opacity;
  }

  .fc {
    container-type: inline-size;
    width: 100%;
    max-width: 520px;
    aspect-ratio: 4 / 3;
    position: relative;
    display: flex;
    overflow: hidden;
    isolation: isolate;
    transform: translateZ(0);
    border-radius: 22px;
    font-family: system-ui, -apple-system, "Helvetica Neue", sans-serif;
    box-shadow: 0 14px 34px -14px rgb(0 0 0 / 0.6), 0 0 0 0.5px rgb(255 255 255 / 0.14);
  }
  .fc.cover-right {
    flex-direction: row-reverse;
  }

  .light {
    --fg: #111;
    --mute: rgb(60 60 67 / 0.62);
    --glass: rgb(255 255 255 / 0.72);
    --sep: rgb(0 0 0 / 0.12);
    --chip: rgb(0 0 0 / 0.07);
    --edit-bg: rgb(0 0 0 / 0.08);
    --btnbg: #111;
    --btnfg: #fff;
    --cbg: #121214;
    --dot: #2c2c30;
    --ini: #fff;
    --pillbg: #fff;
    --pillfg: #111;
    --b1: #fff;
    --b2: #c4c4cc;
    --b3: #e4e4e8;
  }
  .dark {
    --fg: #fff;
    --mute: rgb(235 235 245 / 0.62);
    --glass: rgb(18 18 20 / 0.68);
    --sep: rgb(255 255 255 / 0.16);
    --chip: rgb(255 255 255 / 0.12);
    --edit-bg: rgb(255 255 255 / 0.14);
    --btnbg: #fff;
    --btnfg: #111;
    --cbg: #f1f1f3;
    --dot: #d2d2d8;
    --ini: #111;
    --pillbg: #111;
    --pillfg: #fff;
    --b1: #47474e;
    --b2: #16161a;
    --b3: #0c0c0e;
  }

  .bg {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 24%;
    height: 24%;
    z-index: -1;
    overflow: hidden;
    transform: translate3d(-50%, -50%, 0) scale(4.8);
    background:
      radial-gradient(60% 60% at 22% 20%, var(--b1), transparent),
      radial-gradient(55% 55% at 85% 80%, var(--b2), transparent),
      var(--b3);
    filter: blur(5px) saturate(1.2);
    contain: strict;
  }
  .bg-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
    user-select: none;
  }

  .cover {
    flex: none;
    width: 48cqw;
    position: relative;
    overflow: hidden;
    background:
      radial-gradient(circle, var(--dot) 27%, transparent 30%) 0 0 / 3.4cqw 3.4cqw,
      var(--cbg);
  }
  .cover-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
    user-select: none;
  }
  .pill {
    position: absolute;
    z-index: 1;
    top: 3cqw;
    left: 3cqw;
    max-width: 41cqw;
    padding: 0.9cqw 2.4cqw;
    border-radius: 99px;
    background: var(--pillbg);
    color: var(--pillfg);
    font-size: 2.3cqw;
    line-height: 1.2;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ini {
    position: absolute;
    z-index: 1;
    left: 3.2cqw;
    bottom: 2.2cqw;
    font-size: 18cqw;
    line-height: 1;
    font-weight: 800;
    letter-spacing: -0.06em;
    color: var(--ini);
  }
  .has .ini {
    display: none;
  }

  .panel {
    flex: 1;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 1.1cqw;
    padding: 2.8cqw 3cqw 3.8cqw;
    color: var(--fg);
    background: var(--glass);
    box-shadow: inset 1px 0 0 rgb(255 255 255 / 0.28);
  }
  .fc.cover-right .panel {
    box-shadow: inset -1px 0 0 rgb(255 255 255 / 0.28);
  }
  .top {
    display: flex;
    flex-direction: column;
    gap: 0.9cqw;
    min-width: 0;
  }
  .meta {
    display: flex;
    justify-content: space-between;
    gap: 1.4cqw;
    font-size: 2.1cqw;
    line-height: 1.2;
    color: var(--mute);
    font-weight: 500;
  }
  .meta-slot {
    min-width: 0;
    max-width: 55%;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta-slot-right {
    max-width: 45%;
    text-align: right;
  }
  .title {
    margin: 0;
    font-size: 3.55cqw;
    line-height: 1.18;
    font-weight: 800;
    letter-spacing: -0.025em;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .title.title-editing {
    display: block;
    overflow: visible;
  }
  .title.title-editing .inline-textarea {
    height: calc(3.55cqw * 1.18 * 2);
    overflow-y: auto;
    padding: 0.15cqw 0.6cqw;
    border-radius: 1cqw;
    background: var(--edit-bg);
  }
  .author {
    margin: 0;
    font-size: 2.2cqw;
    line-height: 1.2;
    color: var(--mute);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .author b {
    color: var(--fg);
    font-weight: 600;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75cqw;
    max-height: 4.5cqw;
    overflow: hidden;
  }
  .tags.tags-editing {
    max-height: none;
    overflow: visible;
  }
  .tag {
    font-size: 1.9cqw;
    line-height: 1.2;
    padding: 0.55cqw 1.45cqw;
    border-radius: 99px;
    background: var(--chip);
    white-space: nowrap;
  }
  .tag.more {
    color: var(--mute);
  }

  .bottom {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 1.2cqw;
    min-width: 0;
  }
  .desc {
    flex: 1;
    min-height: 11cqw;
    margin: 0;
    padding: 1.6cqw 2cqw;
    border-radius: 1.8cqw;
    background: var(--chip);
    border: 1px solid var(--sep);
    display: flex;
    align-items: flex-start;
    overflow: hidden;
  }
  .desc-text,
  .desc-text-edit {
    font-size: 2.65cqw;
    line-height: 1.36;
    font-weight: 500;
    color: var(--fg);
    word-break: break-word;
  }
  .desc-text {
    display: -webkit-box;
    -webkit-line-clamp: 5;
    line-clamp: 5;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .stats {
    display: grid;
    grid-template-columns: 1fr 0.9fr 1fr;
    padding-top: 1.1cqw;
    border-top: 1px solid var(--sep);
  }
  .stats div {
    min-width: 0;
  }
  .stats div + div {
    padding-left: 1.4cqw;
    border-left: 1px solid var(--sep);
  }
  .stats b {
    display: block;
    font-size: 2.65cqw;
    line-height: 1.1;
    font-weight: 700;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .stats .stat-rating b {
    font-size: 2.35cqw;
  }
  .stats span {
    display: block;
    margin-top: 0.2cqw;
    font-size: 1.75cqw;
    line-height: 1.15;
    color: var(--mute);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: 1.15cqw;
    min-width: 0;
  }
  .qr {
    flex: none;
    width: 11.4cqw;
    height: 11.4cqw;
    padding: 0.85cqw;
    border: 0;
    border-radius: 1.5cqw;
    background: #fff;
    color: #000;
    cursor: pointer;
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.14);
  }
  .qr :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
  .link {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.25cqw;
  }
  .link b {
    font-size: 2cqw;
    line-height: 1.2;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .link span {
    font-size: 1.75cqw;
    line-height: 1.2;
    color: var(--mute);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .link.link-no-qr {
    justify-content: center;
  }
  .link.link-no-qr span {
    font-size: 2cqw;
    font-weight: 500;
    color: var(--fg);
    opacity: 0.78;
  }
  .btn {
    flex: none;
    padding: 1.15cqw 1.9cqw;
    border-radius: 99px;
    background: var(--btnbg);
    color: var(--btnfg);
    font-size: 1.95cqw;
    line-height: 1.2;
    font-weight: 600;
    white-space: nowrap;
  }

  .prog {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 4cqw;
    display: flex;
    align-items: flex-end;
    background: transparent;
    border-radius: 0;
    z-index: 2;
  }
  .prog-track {
    display: block;
    width: 100%;
    height: 0.9cqw;
    background: var(--sep);
  }
  .prog i {
    display: block;
    height: 100%;
    background: var(--fg);
  }

  .inline-input,
  .inline-textarea {
    display: block;
    width: 100%;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: inherit;
    font: inherit;
    letter-spacing: inherit;
    line-height: inherit;
    text-align: inherit;
    caret-color: currentColor;
    user-select: text;
    -webkit-user-select: text;
    touch-action: manipulation;
  }
  .inline-input-pill {
    min-width: 4ch;
    max-width: 34cqw;
  }
  .inline-input-right {
    text-align: right;
  }
  .inline-textarea {
    resize: none;
    overflow: hidden;
  }
  textarea.inline-textarea.inline-textarea-desc,
  textarea.inline-textarea.desc-text-edit {
    height: 100%;
    overflow-y: auto;
    font-size: 2.65cqw;
    line-height: 1.36;
    font-weight: 500;
    color: var(--fg);
  }
  .stats b.stat-value-active {
    padding: 0.25cqw 0.65cqw;
    margin: -0.25cqw -0.45cqw;
    border-radius: 0.9cqw;
    background: var(--edit-bg);
    box-shadow: inset 0 0 0 1px var(--fg);
    overflow: visible;
  }
  .stats .stat-rating b.inline-rating-row {
    display: inline-flex;
    align-items: baseline;
    gap: 0.45cqw;
    width: 100%;
    min-width: 0;
    overflow: visible;
  }
  .stats .stat-rating b.inline-rating-row > span.inline-rating-star {
    display: inline;
    flex: none;
    margin-top: 0;
    font-size: inherit;
    line-height: inherit;
    color: inherit;
  }
  .inline-author-row {
    display: inline-flex;
    align-items: baseline;
    gap: 0.6cqw;
    width: 100%;
    min-width: 0;
  }
  .inline-author-label {
    flex: none;
  }
  .inline-author-input {
    color: var(--fg);
    font-weight: 600;
  }
  textarea.inline-textarea.inline-tags-input {
    font-size: 2.05cqw;
    line-height: 1.35;
    font-weight: 500;
    color: var(--fg);
    padding: 0.4cqw 0.8cqw;
    border-radius: 1cqw;
    background: var(--edit-bg);
    overflow-y: auto;
  }
  .inline-url-input {
    font-size: 1.75cqw;
    line-height: 1.25;
    color: var(--fg);
    padding: 0.2cqw 0.5cqw;
    border-radius: 0.8cqw;
    background: var(--edit-bg);
  }
  .meta-slot.spot-active,
  .author.spot-active {
    padding: 0.25cqw 0.65cqw;
    border-radius: 0.9cqw;
    background: var(--edit-bg);
    box-shadow: inset 0 0 0 1px var(--fg);
    outline: none;
    overflow: visible;
  }
  .pill.spot-active {
    box-shadow: 0 0 0 1.5px var(--fg);
    outline: none;
  }
  .desc.spot-active {
    box-shadow: inset 0 0 0 1.25px var(--fg);
    outline: none;
  }
  .title.spot-active,
  .tags.spot-active,
  .link.spot-active {
    box-shadow: 0 0 0 1.25px var(--fg);
    border-radius: 1cqw;
    outline: none;
  }

  .spot {
    cursor: pointer;
    transition: outline-color 140ms ease, box-shadow 140ms ease;
    outline: 1.5px solid transparent;
    outline-offset: 2px;
    border-radius: 8px;
  }
  .layout-edit .spot {
    cursor: move;
  }
  .edit-outline {
    outline: 1px dashed rgba(255, 255, 255, 0.62);
    outline-offset: 2px;
  }
  .spot-active {
    outline: 1.5px solid var(--fg);
  }
  .prog.spot-active {
    outline: none;
  }
  .prog.spot-active .prog-track {
    outline: 1.5px solid var(--fg);
    outline-offset: 2px;
  }
</style>
