<script lang="ts">
  import { BookOpen, RefreshCw } from "lucide-svelte";
  import {
    FLEX_CARD_FONT_STACK,
    buildFlexCardOuterShadowCss,
    buildFlexCardScrimCss,
    buildFlexCoverFeatherMaskCss,
    clampNumber,
    computeFlexCardLayout,
    computeTagLinesLayout,
    measureFlexTextWidth,
    wrapTextLines,
    type FlexCardCoverPlacement,
    type FlexCardResolvedRenderState,
  } from "../flexCard";
  import {
    FLEX_COVER_DRAG_THRESHOLD_PX,
    evaluateCoverDragGesture,
    type DynamicIslandPass3State,
  } from "../flexCardMotion";
  import LatticeLoader from "./LatticeLoader.svelte";

  let {
    resolved,
    width,
    height,
    coverUrl = null,
    avatarUrl = null,
    coverLoading = false,
    coverError = false,
    retryCoverLabel = "Retry Cover",
    coverImgEl = $bindable<HTMLImageElement | null>(null),
    editingMode = false,
    showEditorChrome = false,
    isMorphing = false,
    activeRegion = null,
    addCommentHint = "Tap to add comment…",
    addTagsHint = "Tap to edit tags",
    swapCoverHint = "Release to swap side",
    pass3 = null,
    onCoverLoad,
    onCoverError,
    onRetryCover,
    onTapBackground,
    onTapComment,
    onTapTags,
    onCoverPanChange,
    onCoverPlacementSwap,
  }: {
    resolved: FlexCardResolvedRenderState;
    width: number;
    height: number;
    coverUrl?: string | null;
    avatarUrl?: string | null;
    coverLoading?: boolean;
    coverError?: boolean;
    retryCoverLabel?: string;
    coverImgEl?: HTMLImageElement | null;
    editingMode?: boolean;
    showEditorChrome?: boolean;
    isMorphing?: boolean;
    activeRegion?: "background" | "comment" | "tags" | "cover" | null;
    addCommentHint?: string;
    addTagsHint?: string;
    swapCoverHint?: string;
    pass3?: DynamicIslandPass3State | null;
    onCoverLoad?: () => void;
    onCoverError?: () => void;
    onRetryCover?: () => void;
    onTapBackground?: () => void;
    onTapComment?: () => void;
    onTapTags?: () => void;
    onCoverPanChange?: (panX: number, panY: number) => void;
    onCoverPlacementSwap?: (next: FlexCardCoverPlacement) => void;
  } = $props();

  const editorChromeVisible = $derived(editingMode || showEditorChrome);
  const layout = $derived(
    computeFlexCardLayout(
      width,
      height,
      resolved.aspectRatio,
      resolved.shadowEnabled,
      resolved.coverPlacement
    )
  );
  const palette = $derived(resolved.surfacePalette);
  const ink = $derived(resolved.ink);
  const scrimCss = $derived(buildFlexCardScrimCss(layout, palette, resolved.infoBgMode));
  const coverMaskCss = $derived(buildFlexCoverFeatherMaskCss(layout));
  const outerShadowCss = $derived(buildFlexCardOuterShadowCss(layout, palette));

  const titleFontSpec = $derived(
    `800 ${layout.titleFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`
  );
  const tagFontSpec = $derived(
    `600 ${layout.tagFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`
  );
  const reviewFontSpec = $derived(
    `italic 500 ${layout.commentFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`
  );

  // Match exact available tag line budget used by Canvas2D export (`renderFlexCardToContext`)
  const maxTagLinesBySpace = $derived(() => {
    const titleLines = wrapTextLines(resolved.title, layout.infoContentWidth, 2, (s) =>
      measureFlexTextWidth(s, titleFontSpec)
    );
    const hasReview = resolved.personalNote.length > 0;
    const hasName = hasReview && resolved.reviewerNameDisplayed.length > 0;
    let reviewBoxH = 0;
    if (hasReview) {
      const textMaxW = Math.max(
        32,
        layout.infoContentWidth - layout.reviewPadX * 2 - layout.avatarSize - layout.reviewGap
      );
      const revLines = wrapTextLines(resolved.personalNote, textMaxW, layout.maxCommentLines, (s) =>
        measureFlexTextWidth(s, reviewFontSpec)
      );
      const nameBlockH = hasName ? layout.reviewerNameLineHeight + layout.reviewerNameGap : 0;
      reviewBoxH =
        Math.max(layout.avatarSize, nameBlockH + revLines.length * layout.commentLineHeight) +
        layout.reviewPadY * 2;
    }
    const infoBottomY = layout.infoRect.y + layout.infoRect.height - layout.infoContentBottomPad;
    const reviewBoxY = infoBottomY - reviewBoxH;
    const progH = Math.max(layout.progressIconSize, layout.progressFontSize);
    const cursorY =
      layout.infoRect.y +
      layout.infoContentTopPad +
      layout.titlePadBlock * 2 +
      titleLines.length * layout.titleLineHeight +
      layout.sectionGap +
      progH +
      layout.tagTopGap;
    const tagAvailBottomY = hasReview ? reviewBoxY - layout.sectionGap * 0.6 : infoBottomY;
    const availTagH = tagAvailBottomY - cursorY;
    if (availTagH < layout.tagHeight) return 0;
    return Math.min(
      layout.maxTagLines,
      Math.max(
        1,
        Math.floor((availTagH + layout.tagGapY) / (layout.tagHeight + layout.tagGapY))
      )
    );
  });

  const tagLayout = $derived(
    computeTagLinesLayout(
      resolved.selectedTags,
      layout.infoContentWidth,
      layout.tagPadX,
      layout.tagGapX,
      maxTagLinesBySpace(),
      (s) => measureFlexTextWidth(s, tagFontSpec)
    )
  );

  const coverImgTransformCss = $derived(() => {
    const z = clampNumber(resolved.coverTransform.zoom, 1, 2.5);
    const maxShiftPct = ((z - 1) / (2 * z)) * 100;
    const tx = resolved.coverTransform.panX * maxShiftPct;
    const ty = resolved.coverTransform.panY * maxShiftPct;
    return `scale(${z.toFixed(3)}) translate3d(${tx.toFixed(2)}%, ${ty.toFixed(2)}%, 0)`;
  });

  const coverObjectPositionCss = $derived(() => {
    const xPct = ((1 - clampNumber(resolved.coverTransform.panX, -1, 1)) * 50).toFixed(2);
    const yPct = ((1 - clampNumber(resolved.coverTransform.panY, -1, 1)) * 50).toFixed(2);
    return `${xPct}% ${yPct}%`;
  });

  const progressFillWidthCss = $derived(() => {
    const pct = resolved.readingPercent;
    if (pct <= 0) return "0%";
    if (pct >= 100) return "100%";
    return `max(${layout.progressBarHeight.toFixed(2)}px, ${pct}%)`;
  });

  // Direct manipulation state (cover drag-vs-tap & swap, background/comment/tag taps)
  let cardSurfaceEl = $state<HTMLDivElement | null>(null);
  let coverDragPointerId: number | null = null;
  let coverDragStartX = 0;
  let coverDragStartY = 0;
  let coverDragInitialPanX = 0;
  let coverDragInitialPanY = 0;
  let isDraggingCover = $state(false);
  let coverGhostOffset = $state({ x: 0, y: 0 });
  let swapTargetPlacement = $state<FlexCardCoverPlacement | null>(null);
  let suppressTapUntil = 0;

  let regionTapPointerId: number | null = null;
  let regionTapStartX = 0;
  let regionTapStartY = 0;

  $effect(() => {
    if (!editingMode) {
      coverDragPointerId = null;
      regionTapPointerId = null;
      isDraggingCover = false;
      coverGhostOffset = { x: 0, y: 0 };
      swapTargetPlacement = null;
    }
  });

  const guideBorderColor = $derived(
    ink.isLightSurface ? "rgba(15, 23, 42, 0.22)" : "rgba(255, 255, 255, 0.24)"
  );
  const guideActiveBorderColor = $derived(
    ink.isLightSurface ? "rgba(15, 23, 42, 0.45)" : "rgba(255, 255, 255, 0.52)"
  );

  function onSurfacePointerDown(e: PointerEvent) {
    if (!editingMode) return;
    regionTapPointerId = e.pointerId;
    regionTapStartX = e.clientX;
    regionTapStartY = e.clientY;
  }

  function onSurfacePointerUp(e: PointerEvent) {
    if (!editingMode || regionTapPointerId !== e.pointerId) return;
    regionTapPointerId = null;
    if (performance.now() < suppressTapUntil) return;
    const dist = Math.hypot(e.clientX - regionTapStartX, e.clientY - regionTapStartY);
    if (dist <= FLEX_COVER_DRAG_THRESHOLD_PX) {
      onTapBackground?.();
    }
  }

  function onSurfacePointerCancel() {
    regionTapPointerId = null;
  }

  function makeRegionTapHandlers(cb?: () => void) {
    let pid: number | null = null;
    let sx = 0;
    let sy = 0;
    return {
      onpointerdown: (e: PointerEvent) => {
        if (!editingMode) return;
        e.stopPropagation();
        pid = e.pointerId;
        sx = e.clientX;
        sy = e.clientY;
      },
      onpointerup: (e: PointerEvent) => {
        if (!editingMode) return;
        e.stopPropagation();
        if (pid !== e.pointerId) return;
        pid = null;
        if (performance.now() < suppressTapUntil) return;
        if (Math.hypot(e.clientX - sx, e.clientY - sy) <= FLEX_COVER_DRAG_THRESHOLD_PX) {
          cb?.();
        }
      },
      onpointercancel: (e: PointerEvent) => {
        if (!editingMode) return;
        e.stopPropagation();
        pid = null;
      },
      onclick: (e: MouseEvent) => {
        if (!editingMode) return;
        e.stopPropagation();
      },
    };
  }

  const titleTap = makeRegionTapHandlers(undefined);
  const tagsTap = makeRegionTapHandlers(() => onTapTags?.());
  const commentTap = makeRegionTapHandlers(() => onTapComment?.());

  function onCoverPointerDown(e: PointerEvent) {
    if (!editingMode) return;
    if ((e.target as HTMLElement | null)?.closest("button")) return;
    e.stopPropagation();
    coverDragPointerId = e.pointerId;
    coverDragStartX = e.clientX;
    coverDragStartY = e.clientY;
    coverDragInitialPanX = resolved.coverTransform.panX;
    coverDragInitialPanY = resolved.coverTransform.panY;
    isDraggingCover = false;
    coverGhostOffset = { x: 0, y: 0 };
    swapTargetPlacement = null;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onCoverPointerMove(e: PointerEvent) {
    if (!editingMode || coverDragPointerId !== e.pointerId) return;
    e.stopPropagation();
    const rect = cardSurfaceEl?.getBoundingClientRect() ?? {
      left: 0,
      top: 0,
      width: layout.cardRect.width,
      height: layout.cardRect.height,
    };
    const res = evaluateCoverDragGesture({
      startX: coverDragStartX,
      startY: coverDragStartY,
      currentX: e.clientX,
      currentY: e.clientY,
      cardRect: rect,
      direction: layout.direction,
      currentPlacement: resolved.coverPlacement,
      initialPanX: coverDragInitialPanX,
      initialPanY: coverDragInitialPanY,
    });
    if (!res.exceededThreshold) return;
    isDraggingCover = true;
    coverGhostOffset = {
      x: Math.max(-36, Math.min(36, res.dragOffsetX * 0.25)),
      y: Math.max(-36, Math.min(36, res.dragOffsetY * 0.25)),
    };
    swapTargetPlacement = res.swapTargetPlacement;
    if (!res.swapTargetPlacement) {
      onCoverPanChange?.(res.panX, res.panY);
    }
  }

  function onCoverPointerUp(e: PointerEvent) {
    if (!editingMode || coverDragPointerId !== e.pointerId) return;
    e.stopPropagation();
    try {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // Ignore already released.
    }
    if (isDraggingCover) {
      suppressTapUntil = performance.now() + 260;
      if (swapTargetPlacement) {
        onCoverPlacementSwap?.(swapTargetPlacement);
      }
    }
    coverDragPointerId = null;
    isDraggingCover = false;
    coverGhostOffset = { x: 0, y: 0 };
    swapTargetPlacement = null;
  }

  const coverOpacityStyle = $derived(pass3 ? `opacity: ${pass3.coverOpacity.toFixed(3)};` : "");
  const headerPass3Style = $derived(
    pass3
      ? `opacity: ${pass3.headerOpacity.toFixed(3)};`
      : ""
  );
  const lowerPass3Style = $derived(
    pass3
      ? `opacity: ${pass3.lowerOpacity.toFixed(3)}; transform: translate3d(0px, ${pass3.lowerTranslateYPx.toFixed(2)}px, 0);`
      : ""
  );
</script>

<!-- Pure non-interactive display surface; reserves exact outer shadow safe padding when Shadow ON -->
<div
  data-flex-card-stage
  data-flex-aspect={resolved.aspectRatio}
  data-flex-group={layout.group}
  data-flex-direction={layout.direction}
  data-flex-bg-mode={resolved.infoBgMode}
  data-flex-shadow={resolved.shadowEnabled ? "on" : "off"}
  class="pointer-events-none relative shrink-0 select-none"
  style="
    width: {layout.outerWidth}px;
    height: {layout.outerHeight}px;
    padding: {layout.shadow.padTop}px {layout.shadow.padRight}px {layout.shadow.padBottom}px {layout.shadow.padLeft}px;
    overflow: visible;
  "
>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={cardSurfaceEl}
    data-flex-card-surface
    data-flex-aspect={resolved.aspectRatio}
    data-flex-shadow={resolved.shadowEnabled ? "on" : "off"}
    onpointerdown={onSurfacePointerDown}
    onpointerup={onSurfacePointerUp}
    onpointercancel={onSurfacePointerCancel}
    class="relative overflow-hidden {editingMode ? 'pointer-events-auto cursor-pointer' : ''}"
    style="
      width: {layout.cardRect.width}px;
      height: {layout.cardRect.height}px;
      border-radius: {layout.cardRect.radius}px;
      background-color: {palette.surfaceHex};
      transition: background-color 220ms ease-out;
      box-shadow: {outerShadowCss};
      font-family: {FLEX_CARD_FONT_STACK};
      color: {ink.textPrimary};
    "
  >
    <!-- Cover-derived 90% blur backdrop behind text/info area when Blur mode is active -->
    {#if resolved.infoBgMode === "blur" && coverUrl}
      <div
        aria-hidden="true"
        class="pointer-events-none absolute inset-0 z-0 h-full w-full"
        style="background: radial-gradient(circle at 42% 40%, color-mix(in srgb, {palette.accentStart} 24%, {palette.surfaceHex}), {palette.surfaceHex});"
      ></div>
      <img
        src={coverUrl}
        alt=""
        aria-hidden="true"
        crossorigin="anonymous"
        draggable="false"
        data-flex-blur-backdrop
        class="pointer-events-none absolute inset-0 z-0 h-full w-full object-cover"
        style="
          object-position: {coverObjectPositionCss()};
          filter: blur({layout.infoBgBlurPx}px);
          transform: scale(1.26) translateZ(0);
        "
      />
    {/if}

    <!-- Rule 1: High-Quality Original Cover Art (largest visual surface area, object-cover) -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      data-flex-cover-zone
      onpointerdown={onCoverPointerDown}
      onpointermove={onCoverPointerMove}
      onpointerup={onCoverPointerUp}
      onpointercancel={onCoverPointerUp}
      onclick={(e) => {
        if (editingMode) e.stopPropagation();
      }}
      class="absolute z-[2] overflow-hidden {editingMode ? 'pointer-events-auto cursor-grab active:cursor-grabbing' : ''}"
      style="
        left: {layout.coverRect.x}px;
        top: {layout.coverRect.y}px;
        width: {layout.coverRect.width}px;
        height: {layout.coverRect.height}px;
        {editingMode ? 'touch-action: none;' : ''}
        {isDraggingCover ? `transform: translate3d(${coverGhostOffset.x.toFixed(1)}px, ${coverGhostOffset.y.toFixed(1)}px, 0) scale(0.97); transition: none;` : ''}
        {coverOpacityStyle}
        {resolved.infoBgMode === 'blur' && coverUrl
          ? `mask-image: ${coverMaskCss}; -webkit-mask-image: ${coverMaskCss};`
          : ''}
      "
    >
      {#if coverUrl}
        <img
          bind:this={coverImgEl}
          src={coverUrl}
          alt={resolved.title}
          crossorigin="anonymous"
          draggable="false"
          onload={onCoverLoad}
          onerror={onCoverError}
          class="h-full w-full object-cover"
          style="
            object-position: {coverObjectPositionCss()};
            transform: {coverImgTransformCss()};
          "
        />
      {:else if coverLoading}
        <div
          class="flex h-full w-full items-center justify-center"
          style="background: radial-gradient(circle at 45% 42%, rgba(148, 163, 184, 0.14), rgba(15, 17, 25, 0.94));"
        >
          <LatticeLoader size="sm" tone="inherit" inline />
        </div>
      {:else}
        <div
          class="flex h-full w-full flex-col items-center justify-center gap-2 p-3 text-center"
          style="background: radial-gradient(circle at 45% 42%, rgba(148, 163, 184, 0.16), rgba(15, 17, 25, 0.92));"
        >
          <svg
            width={Math.round(Math.min(layout.coverRect.width, layout.coverRect.height) * 0.24)}
            height={Math.round(Math.min(layout.coverRect.width, layout.coverRect.height) * 0.24)}
            viewBox="0 0 100 100"
            fill="none"
            aria-hidden="true"
            style="opacity: 0.22;"
          >
            <rect x="3" y="3" width="94" height="94" rx="24" fill="#181a24" />
            <path
              d="M21 31.8C21 28.4 24.7 26.4 27.6 28.2L50 41.8L72.4 28.2C75.3 26.4 79 28.4 79 31.8V61.2C79 61.9 78.5 62.5 77.8 62.7C69.1 64.9 60.4 68.7 52.8 73.7V53.6L50 51.9L47.2 53.6V73.7C39.6 68.7 30.9 64.9 22.2 62.7C21.5 62.5 21 61.9 21 61.2V31.8Z"
              fill="#f8fafc"
            />
            <path d="M49.5 52.7L75.6 37.6V41.5L53.4 54.4V73.7H49.5V52.7Z" fill="#0b0d14" />
            <path
              d="M53.4 54.4L75.6 41.5V60.2C68.1 62.5 60.6 66.2 53.4 70.9V54.4Z"
              fill={palette.accentStart}
            />
          </svg>
          {#if coverError && onRetryCover}
            <button
              type="button"
              onpointerdown={(e) => e.stopPropagation()}
              onpointerup={(e) => e.stopPropagation()}
              onclick={(e) => {
                e.stopPropagation();
                onRetryCover();
              }}
              class="pointer-events-auto inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[10px] font-semibold"
              style="border-color: rgba(255, 255, 255, 0.2); background-color: rgba(9, 11, 16, 0.72); color: #f8fafc;"
            >
              <RefreshCw size={10} />
              <span>{retryCoverLabel}</span>
            </button>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Soft gradient scrim blending cover into text surface (ALWAYS ON, even Shadow OFF) -->
    <div
      aria-hidden="true"
      data-flex-scrim
      class="pointer-events-none absolute inset-0 z-[5]"
      style="background: {scrimCss};"
    ></div>

    <!-- Subtle ambient corner glow wash inside card when Shadow ON -->
    {#if resolved.shadowEnabled}
      <div
        aria-hidden="true"
        class="pointer-events-none absolute inset-0 z-[6]"
        style="background: radial-gradient(circle at 92% 8%, rgba({palette.glowRgb}, 0.11) 0%, transparent 62%);"
      ></div>
    {/if}

    <!-- Swap Drop-Zone Indicator while dragging cover across midline -->
    {#if editingMode && isDraggingCover && swapTargetPlacement !== null}
      <div
        aria-hidden="true"
        data-flex-cover-swap-indicator
        class="pointer-events-none absolute z-[35] flex items-center justify-center rounded-xl border border-dashed text-[11px] font-semibold"
        style="
          left: {layout.infoRect.x + 8}px;
          top: {layout.infoRect.y + 8}px;
          width: {Math.max(24, layout.infoRect.width - 16)}px;
          height: {Math.max(24, layout.infoRect.height - 16)}px;
          border-color: {guideActiveBorderColor};
          background-color: rgba(15, 23, 42, 0.42);
          color: #f8fafc;
          backdrop-filter: blur(6px);
        "
      >
        {swapCoverHint}
      </div>
    {/if}

    <!-- Info Stack Zone (Rules 3, 4, 5, 6) -->
    <div
      data-flex-info-zone
      class="pointer-events-none absolute z-10 flex flex-col"
      style="
        left: {layout.infoRect.x}px;
        top: {layout.infoRect.y}px;
        width: {layout.infoRect.width}px;
        height: {layout.infoRect.height}px;
        padding: {layout.infoContentTopPad}px {layout.infoContentPadX}px {layout.infoContentBottomPad}px;
      "
    >
      <div class="flex shrink-0 flex-col" style={headerPass3Style}>
        <!-- Rule 3: High-contrast bold title clamped strictly to max 2 lines with Vietnamese diacritic headroom -->
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="relative shrink-0 {editorChromeVisible ? 'rounded-lg px-1 -mx-1' : ''} {editingMode ? 'pointer-events-auto' : ''}"
          {...titleTap}
        >
          {#if editorChromeVisible}
            <span
              data-flex-layout-guide
              aria-hidden="true"
              class="pointer-events-none absolute inset-0 rounded-lg"
              style="border: 1px solid {guideBorderColor}; opacity: {editingMode ? 1 : 0.45}; transition: opacity 180ms ease-out;"
            ></span>
          {/if}
          <h3
            data-flex-title
            class="m-0 shrink-0 font-extrabold tracking-tight"
            style="
              font-size: {layout.titleFontSize.toFixed(2)}px;
              line-height: 1.28;
              padding-block: {layout.titlePadBlock.toFixed(2)}px;
              color: {ink.textPrimary};
              display: -webkit-box;
              -webkit-line-clamp: 2;
              -webkit-box-orient: vertical;
              overflow: hidden;
              overflow-wrap: anywhere;
            "
          >
            {resolved.title}
          </h3>
        </div>

        <!-- Rule 4: Reading Progress Row (book icon + "{pct}%" + pill progress bar) -->
        <div
          data-flex-progress-row
          class="flex shrink-0 items-center"
          style="
            margin-top: {layout.sectionGap}px;
            gap: {layout.progressRowGap.toFixed(2)}px;
          "
        >
        <div
          class="flex shrink-0 items-center"
          style="gap: {(layout.progressRowGap * 0.65).toFixed(2)}px;"
        >
          <BookOpen
            size={layout.progressIconSize}
            strokeWidth={2.1}
            class="shrink-0"
            style="color: {palette.accentStart};"
          />
          <span
            class="font-bold"
            style="
              font-size: {layout.progressFontSize.toFixed(2)}px;
              line-height: 1;
              color: {ink.textPrimary};
              font-variant-numeric: tabular-nums;
            "
          >
            {resolved.readingPercent}%
          </span>
        </div>

        <div
          class="min-w-0 flex-1 overflow-hidden rounded-full"
          style="
            height: {layout.progressBarHeight.toFixed(2)}px;
            background-color: {ink.trackBg};
          "
        >
          {#if resolved.readingPercent > 0}
            <div
              class="h-full rounded-full"
              style="
                width: {progressFillWidthCss()};
                background: linear-gradient(90deg, {palette.accentStart}, {palette.accentEnd});
              "
            ></div>
          {/if}
        </div>
      </div>
      </div>

      <div class="flex min-h-0 flex-1 flex-col" style={lowerPass3Style}>
      <!-- Rule 5: Multi-line Wrapping Tags (max 3 lines) + "+{N}" Overflow Pill -->
      {#if tagLayout.rows.length > 0 || editorChromeVisible}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          data-flex-tags-container
          {...tagsTap}
          class="relative flex shrink-0 flex-col overflow-hidden {editorChromeVisible ? 'rounded-lg p-1 -m-1' : ''} {editingMode ? 'pointer-events-auto cursor-pointer' : ''}"
          style="
            margin-top: {layout.tagTopGap}px;
            gap: {layout.tagGapY.toFixed(2)}px;
          "
        >
          {#if editorChromeVisible}
            <span
              data-flex-layout-guide
              aria-hidden="true"
              class="pointer-events-none absolute inset-0 rounded-lg"
              style="border: 1px solid {activeRegion === 'tags' ? guideActiveBorderColor : guideBorderColor}; opacity: {editingMode ? 1 : 0.45}; transition: opacity 180ms ease-out;"
            ></span>
          {/if}
          {#if tagLayout.rows.length > 0}
            {#each tagLayout.rows as row, rowIdx (`row-${rowIdx}`)}
              <div
                data-flex-tags-row
                class="flex flex-nowrap items-center overflow-hidden"
                style="gap: {layout.tagGapX.toFixed(2)}px;"
              >
                {#each row as chip, idx (`${chip.isOverflow ? "ov" : "t"}-${rowIdx}-${idx}-${chip.label}`)}
                  <span
                    data-flex-tag-chip
                    data-flex-tag-overflow={chip.isOverflow ? "true" : undefined}
                    class="inline-flex shrink-0 items-center justify-center rounded-full whitespace-nowrap"
                    style="
                      height: {layout.tagHeight.toFixed(2)}px;
                      padding: 0 {layout.tagPadX.toFixed(2)}px;
                      font-size: {layout.tagFontSize.toFixed(2)}px;
                      line-height: 1;
                      font-weight: {chip.isOverflow ? 700 : 600};
                      background-color: {chip.isOverflow ? ink.tagOverflowBg : ink.tagBg};
                      border: 1px solid {chip.isOverflow ? ink.tagOverflowBorder : ink.tagBorder};
                      color: {chip.isOverflow ? ink.tagOverflowText : ink.tagText};
                    "
                  >
                    {chip.label}
                  </span>
                {/each}
              </div>
            {/each}
          {:else}
            <span
              class="inline-flex w-fit items-center rounded-full px-2 py-0.5 text-[10px] font-medium"
              style="color: {ink.textSecondary}; border: 1px dashed {guideBorderColor};"
            >
              {addTagsHint}
            </span>
          {/if}
        </div>
      {/if}

      <!-- Rule 6: Bottom Review Block (avatar + optional fixed bold name + italic comment) -->
      {#if resolved.personalNote.length > 0 || editorChromeVisible}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          data-flex-review-block
          {...commentTap}
          class="relative mt-auto flex shrink-0 items-center {editingMode ? 'pointer-events-auto cursor-pointer' : ''}"
          style="
            padding: {layout.reviewPadY}px {layout.reviewPadX}px;
            gap: {layout.reviewGap}px;
            border-radius: {layout.reviewRadius}px;
            background-color: {ink.reviewBg};
            border: 1px solid {ink.reviewBorder};
          "
        >
          {#if editorChromeVisible}
            <span
              data-flex-layout-guide
              aria-hidden="true"
              class="pointer-events-none absolute inset-0"
              style="border-radius: {layout.reviewRadius}px; border: 1px solid {activeRegion === 'comment' ? guideActiveBorderColor : guideBorderColor}; opacity: {editingMode ? 1 : 0.45}; transition: opacity 180ms ease-out;"
            ></span>
          {/if}
          <div
            data-flex-review-avatar
            class="relative flex shrink-0 items-center justify-center overflow-hidden rounded-full"
            style="
              width: {layout.avatarSize}px;
              height: {layout.avatarSize}px;
              border: 1px solid {ink.avatarRing};
              background: linear-gradient(135deg, {ink.avatarFallbackBgStart}, {ink.avatarFallbackBgEnd});
            "
          >
            {#if avatarUrl}
              <img src={avatarUrl} alt="" draggable="false" class="h-full w-full object-cover" />
            {:else}
              <svg
                width={layout.avatarSize}
                height={layout.avatarSize}
                viewBox="0 0 100 100"
                fill="none"
                aria-hidden="true"
              >
                <circle cx="50" cy="41" r="15" fill={ink.avatarFallbackFg} />
                <path
                  d="M23.5 84.5C27.5 68.5 37.8 60.5 50 60.5C62.2 60.5 72.5 68.5 76.5 84.5Z"
                  fill={ink.avatarFallbackFg}
                />
              </svg>
            {/if}
          </div>

          <div class="flex min-w-0 flex-1 flex-col" style="gap: {layout.reviewerNameGap.toFixed(2)}px;">
            {#if resolved.reviewerNameDisplayed.length > 0}
              <span
                data-flex-reviewer-name
                class="truncate"
                style="
                  font-family: {FLEX_CARD_FONT_STACK};
                  font-size: {layout.reviewerNameFontSize.toFixed(2)}px;
                  line-height: 1.24;
                  font-weight: 700;
                  font-style: normal;
                  color: {ink.textPrimary};
                "
              >
                {resolved.reviewerNameDisplayed}
              </span>
            {/if}
            <p
              data-flex-review-text
              class="m-0 italic"
              style="
                font-size: {layout.commentFontSize.toFixed(2)}px;
                line-height: 1.32;
                font-weight: 500;
                color: {ink.textSecondary};
                opacity: {resolved.personalNote.length > 0 ? 1 : 0.6};
                display: -webkit-box;
                -webkit-line-clamp: {layout.maxCommentLines};
                -webkit-box-orient: vertical;
                overflow: hidden;
                overflow-wrap: anywhere;
              "
            >
              {resolved.personalNote.length > 0 ? resolved.personalNote : addCommentHint}
            </p>
          </div>
        </div>
      {/if}
      </div>
    </div>

    <!-- Rule 2: Fixed Brand Anchor (RtMaga icon + wordmark pinned top-right on every ratio) -->
    <div
      data-flex-brand-lockup
      class="pointer-events-none absolute z-20 inline-flex items-center rounded-full"
      style="
        top: {layout.brandInsetTop}px;
        right: {layout.brandInsetRight}px;
        height: {layout.brandPillHeight.toFixed(2)}px;
        padding: {layout.brandPadY.toFixed(2)}px {layout.brandPadX.toFixed(2)}px;
        gap: {layout.brandGap.toFixed(2)}px;
        background-color: rgba(9, 11, 16, 0.74);
        border: 1px solid rgba(255, 255, 255, 0.16);
      "
    >
      <svg
        width={layout.brandIconSize}
        height={layout.brandIconSize}
        viewBox="0 0 100 100"
        fill="none"
        aria-hidden="true"
        class="shrink-0"
      >
        <rect x="3" y="3" width="94" height="94" rx="24" fill="#181a24" />
        <rect
          x="4.25"
          y="4.25"
          width="91.5"
          height="91.5"
          rx="22.75"
          stroke="rgba(255, 255, 255, 0.18)"
          stroke-width="2"
        />
        <path
          d="M21 31.8C21 28.4 24.7 26.4 27.6 28.2L50 41.8L72.4 28.2C75.3 26.4 79 28.4 79 31.8V61.2C79 61.9 78.5 62.5 77.8 62.7C69.1 64.9 60.4 68.7 52.8 73.7V53.6L50 51.9L47.2 53.6V73.7C39.6 68.7 30.9 64.9 22.2 62.7C21.5 62.5 21 61.9 21 61.2V31.8Z"
          fill="#f8fafc"
        />
        <path d="M49.5 52.7L75.6 37.6V41.5L53.4 54.4V73.7H49.5V52.7Z" fill="#0b0d14" />
        <path
          d="M53.4 54.4L75.6 41.5V60.2C68.1 62.5 60.6 66.2 53.4 70.9V54.4Z"
          fill={palette.accentStart}
        />
      </svg>
      <span
        class="font-bold tracking-tight"
        style="
          font-size: {layout.brandFontSize.toFixed(2)}px;
          line-height: 1;
          color: #f8fafc;
        "
      >
        RtMaga
      </span>
    </div>

    <!-- Crisp Card Rim Border -->
    <div
      aria-hidden="true"
      class="pointer-events-none absolute inset-0 z-40"
      style="
        border-radius: inherit;
        border: 1px solid {resolved.shadowEnabled ? ink.cardBorderShadowOn : ink.cardBorderShadowOff};
      "
    ></div>
  </div>
</div>
