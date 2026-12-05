<script lang="ts">
  import { BookOpen, RefreshCw } from "lucide-svelte";
  import {
    FLEX_CARD_FONT_STACK,
    buildFlexCardOuterShadowCss,
    buildFlexCardScrimCss,
    clampNumber,
    computeFlexCardLayout,
    computeTagRowLayout,
    measureFlexTextWidth,
    type FlexCardResolvedRenderState,
  } from "../flexCard";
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
    interactive = false,
    draggingCover = false,
    surfaceEl = $bindable<HTMLDivElement | null>(null),
    coverBoxEl = $bindable<HTMLDivElement | null>(null),
    coverImgEl = $bindable<HTMLImageElement | null>(null),
    glareOverlayEl = $bindable<HTMLDivElement | null>(null),
    onCoverLoad,
    onCoverError,
    onRetryCover,
    onCoverPointerDown,
    onCoverPointerMove,
    onCoverPointerUp,
    onCardPointerEnter,
    onCardPointerMove,
    onCardPointerLeave,
  }: {
    resolved: FlexCardResolvedRenderState;
    width: number;
    height: number;
    coverUrl?: string | null;
    avatarUrl?: string | null;
    coverLoading?: boolean;
    coverError?: boolean;
    retryCoverLabel?: string;
    interactive?: boolean;
    draggingCover?: boolean;
    surfaceEl?: HTMLDivElement | null;
    coverBoxEl?: HTMLDivElement | null;
    coverImgEl?: HTMLImageElement | null;
    glareOverlayEl?: HTMLDivElement | null;
    onCoverLoad?: () => void;
    onCoverError?: () => void;
    onRetryCover?: () => void;
    onCoverPointerDown?: (e: PointerEvent) => void;
    onCoverPointerMove?: (e: PointerEvent) => void;
    onCoverPointerUp?: (e: PointerEvent) => void;
    onCardPointerEnter?: (e: PointerEvent) => void;
    onCardPointerMove?: (e: PointerEvent) => void;
    onCardPointerLeave?: () => void;
  } = $props();

  const layout = $derived(
    computeFlexCardLayout(width, height, resolved.aspectRatio, resolved.shadowEnabled)
  );
  const palette = $derived(resolved.surfacePalette);
  const scrimCss = $derived(buildFlexCardScrimCss(layout, palette));
  const outerShadowCss = $derived(buildFlexCardOuterShadowCss(layout, palette));

  const tagFontSpec = $derived(
    `600 ${layout.tagFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`
  );
  const tagRow = $derived(
    computeTagRowLayout(
      resolved.selectedTags,
      layout.infoContentWidth,
      layout.tagPadX,
      layout.tagGap,
      layout.maxVisibleTags,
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
</script>

<!-- Outer export-parity stage: reserves exact outer shadow safe padding when Shadow is ON -->
<div
  data-flex-card-stage
  data-flex-aspect={resolved.aspectRatio}
  data-flex-group={layout.group}
  data-flex-direction={layout.direction}
  data-flex-shadow={resolved.shadowEnabled ? "on" : "off"}
  class="relative shrink-0 select-none"
  style="
    width: {layout.outerWidth}px;
    height: {layout.outerHeight}px;
    padding: {layout.shadow.padTop}px {layout.shadow.padRight}px {layout.shadow.padBottom}px {layout.shadow.padLeft}px;
    overflow: visible;
  "
>
  <!-- Unified Flex Card Frame -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={surfaceEl}
    onpointerenter={onCardPointerEnter}
    onpointermove={onCardPointerMove}
    onpointerleave={onCardPointerLeave}
    data-flex-card-surface
    data-flex-aspect={resolved.aspectRatio}
    data-flex-shadow={resolved.shadowEnabled ? "on" : "off"}
    class="relative overflow-hidden"
    style="
      width: {layout.cardRect.width}px;
      height: {layout.cardRect.height}px;
      border-radius: {layout.cardRect.radius}px;
      background-color: {palette.surfaceHex};
      box-shadow: {outerShadowCss};
      font-family: {FLEX_CARD_FONT_STACK};
      color: #f8fafc;
      transform-origin: center center;
    "
  >
    <!-- Rule 1: Cover Art Layer (largest visual surface area, object-cover, zero stretch) -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      bind:this={coverBoxEl}
      onpointerdown={interactive ? onCoverPointerDown : undefined}
      onpointermove={interactive ? onCoverPointerMove : undefined}
      onpointerup={interactive ? onCoverPointerUp : undefined}
      onpointercancel={interactive ? onCoverPointerUp : undefined}
      data-flex-cover-zone
      class="absolute overflow-hidden {interactive && coverUrl
        ? draggingCover
          ? 'cursor-grabbing'
          : 'cursor-grab'
        : ''}"
      style="
        left: {layout.coverRect.x}px;
        top: {layout.coverRect.y}px;
        width: {layout.coverRect.width}px;
        height: {layout.coverRect.height}px;
        touch-action: {interactive ? 'none' : 'auto'};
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
          class="h-full w-full object-cover will-change-transform"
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
              onclick={(e) => {
                e.stopPropagation();
                onRetryCover();
              }}
              class="inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[10px] font-semibold"
              style="border-color: rgba(255, 255, 255, 0.2); background-color: rgba(9, 11, 16, 0.72); color: #f8fafc;"
            >
              <RefreshCw size={10} />
              <span>{retryCoverLabel}</span>
            </button>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Soft dark gradient scrim blending cover into info surface (ALWAYS ON, even Shadow OFF) -->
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
      <!-- Rule 3: High-contrast bold title clamped strictly to max 2 lines with Vietnamese diacritic headroom -->
      <h3
        data-flex-title
        class="m-0 shrink-0 font-extrabold tracking-tight"
        style="
          font-size: {layout.titleFontSize.toFixed(2)}px;
          line-height: 1.28;
          padding-block: {layout.titlePadBlock.toFixed(2)}px;
          color: #f8fafc;
          display: -webkit-box;
          -webkit-line-clamp: 2;
          -webkit-box-orient: vertical;
          overflow: hidden;
          overflow-wrap: anywhere;
        "
      >
        {resolved.title}
      </h3>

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
              color: #f8fafc;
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
            background-color: rgba(255, 255, 255, 0.14);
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

      <!-- Rule 5: Bounded Tags Row + "+{N}" Overflow Pill (single non-wrapping row) -->
      {#if tagRow.chips.length > 0}
        <div
          data-flex-tags-row
          class="flex shrink-0 flex-nowrap items-center overflow-hidden"
          style="
            margin-top: {layout.sectionGap}px;
            gap: {layout.tagGap.toFixed(2)}px;
          "
        >
          {#each tagRow.chips as chip, idx (`${chip.isOverflow ? "ov" : "t"}-${idx}-${chip.label}`)}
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
                background-color: {chip.isOverflow
                  ? 'rgba(255, 255, 255, 0.15)'
                  : 'rgba(255, 255, 255, 0.085)'};
                border: 1px solid {chip.isOverflow
                  ? 'rgba(255, 255, 255, 0.24)'
                  : 'rgba(255, 255, 255, 0.14)'};
                color: {chip.isOverflow ? '#f8fafc' : 'rgba(248, 250, 252, 0.88)'};
              "
            >
              {chip.label}
            </span>
          {/each}
        </div>
      {/if}

      <!-- Rule 6: Bottom Review Block (pinned bottom of info section; omitted cleanly if empty) -->
      {#if resolved.personalNote.length > 0}
        <div
          data-flex-review-block
          class="mt-auto flex shrink-0 items-center"
          style="
            padding: {layout.reviewPadY}px {layout.reviewPadX}px;
            gap: {layout.reviewGap}px;
            border-radius: {layout.reviewRadius}px;
            background-color: rgba(7, 9, 15, 0.58);
            border: 1px solid rgba(255, 255, 255, 0.12);
          "
        >
          <!-- Circular User Avatar (or minimalist fallback silhouette) -->
          <div
            data-flex-review-avatar
            class="relative flex shrink-0 items-center justify-center overflow-hidden rounded-full"
            style="
              width: {layout.avatarSize}px;
              height: {layout.avatarSize}px;
              border: 1px solid rgba(255, 255, 255, 0.22);
              background: linear-gradient(135deg, rgba(255, 255, 255, 0.15), rgba(255, 255, 255, 0.05));
            "
          >
            {#if avatarUrl}
              <img
                src={avatarUrl}
                alt=""
                draggable="false"
                class="h-full w-full object-cover"
              />
            {:else}
              <svg
                width={layout.avatarSize}
                height={layout.avatarSize}
                viewBox="0 0 100 100"
                fill="none"
                aria-hidden="true"
              >
                <circle cx="50" cy="41" r="15" fill="rgba(248, 250, 252, 0.78)" />
                <path
                  d="M23.5 84.5C27.5 68.5 37.8 60.5 50 60.5C62.2 60.5 72.5 68.5 76.5 84.5Z"
                  fill="rgba(248, 250, 252, 0.78)"
                />
              </svg>
            {/if}
          </div>

          <!-- Italic Personal Comment (clamped cleanly with ellipsis) -->
          <p
            data-flex-review-text
            class="m-0 min-w-0 flex-1 italic"
            style="
              font-size: {layout.commentFontSize.toFixed(2)}px;
              line-height: 1.34;
              font-weight: 500;
              color: rgba(248, 250, 252, 0.88);
              display: -webkit-box;
              -webkit-line-clamp: {layout.maxCommentLines};
              -webkit-box-orient: vertical;
              overflow: hidden;
              overflow-wrap: anywhere;
            "
          >
            {resolved.personalNote}
          </p>
        </div>
      {/if}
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
        background-color: rgba(9, 11, 16, 0.72);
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

    <!-- Subtle Specular Glare Overlay for interactive 3D tilt (zero effect at rest / export) -->
    {#if interactive}
      <div
        bind:this={glareOverlayEl}
        aria-hidden="true"
        data-flex-specular-glare
        class="pointer-events-none absolute z-30"
        style="
          width: 180%;
          height: 180%;
          left: -40%;
          top: -40%;
          background: radial-gradient(circle at center, rgba(255, 255, 255, 0.36) 0%, rgba(255, 255, 255, 0.1) 28%, transparent 58%);
          opacity: 0;
          transform: translate3d(0%, 0%, 0);
        "
      ></div>
    {/if}

    <!-- Crisp Card Rim Border -->
    <div
      aria-hidden="true"
      class="pointer-events-none absolute inset-0 z-40"
      style="
        border-radius: inherit;
        border: 1px solid {resolved.shadowEnabled
          ? 'rgba(255, 255, 255, 0.14)'
          : 'rgba(255, 255, 255, 0.11)'};
      "
    ></div>
  </div>
</div>
