<script lang="ts">
  import {
    computeOverlayTypography,
    normalizeRect,
    rectToPercentStyle,
    type BubbleRole,
    type NormalizedRect,
  } from "../overlayTypography";
  import { aiTranslateStore } from "../stores/aiTranslate.svelte";
  import type { TranslatedRegionView } from "../types";

  let {
    pageToken,
    overlayWidth,
    overlayHeight,
    bubbleZoomEnabled = false,
    translationEnabled = false,
    peekOriginal = false,
    activeBubbleKey = null,
  }: {
    pageToken: string;
    overlayWidth: number;
    overlayHeight: number;
    bubbleZoomEnabled?: boolean;
    translationEnabled?: boolean;
    peekOriginal?: boolean;
    activeBubbleKey?: string | null;
  } = $props();

  const pageResult = $derived(aiTranslateStore.getPageResult(pageToken));
  const regions = $derived<TranslatedRegionView[]>(pageResult?.regions ?? []);

  function regionKey(region: TranslatedRegionView, idx: number): string {
    return `${pageToken}:${region.id ?? idx}:${region.bbox[0]},${region.bbox[1]},${region.bbox[2]},${region.bbox[3]}`;
  }

  function resolveRect(region: TranslatedRegionView): NormalizedRect {
    return normalizeRect(region.rect, region.bbox);
  }

  function resolveRole(region: TranslatedRegionView): BubbleRole {
    return region.role ?? "dialogue";
  }

  function roleSurfaceStyle(role: BubbleRole, isFocusedBubble: boolean): string {
    const focusRing = isFocusedBubble
      ? "0 0 0 2px var(--accent), 0 2px 8px rgba(0,0,0,0.22)"
      : "0 1px 4px rgba(0,0,0,0.16)";

    switch (role) {
      case "thought":
        return `background-color: rgba(245, 247, 255, 0.92); color: #1e2438; border: 1px dashed rgba(99, 102, 241, 0.45); border-radius: 0.85rem; font-style: italic; font-weight: 500; box-shadow: ${focusRing};`;
      case "narration":
        return `background-color: rgba(20, 22, 28, 0.9); color: #f4f4f7; border: 1px solid rgba(255, 255, 255, 0.16); border-radius: 0.25rem; font-weight: 500; box-shadow: ${focusRing};`;
      case "sfx":
        return `background-color: rgba(252, 252, 253, 0.88); color: #b91c1c; border-radius: 0.375rem; font-weight: 800; letter-spacing: 0.02em; box-shadow: ${focusRing};`;
      case "dialogue":
      default:
        return `background-color: rgba(252, 252, 253, 0.94); color: #111116; border-radius: 0.5rem; font-weight: 600; box-shadow: ${focusRing};`;
    }
  }
</script>

{#if (bubbleZoomEnabled || translationEnabled) && regions.length > 0 && overlayWidth > 20 && overlayHeight > 20}
  <div
    class="pointer-events-none absolute inset-0 z-15 overflow-hidden select-none"
    aria-hidden={!translationEnabled && !bubbleZoomEnabled}
  >
    {#each regions as region, idx (regionKey(region, idx))}
      {@const key = regionKey(region, idx)}
      {@const rect = resolveRect(region)}
      {@const role = resolveRole(region)}
      {@const isFocusedBubble = bubbleZoomEnabled && activeBubbleKey === key}
      {@const showText = translationEnabled && !peekOriginal && region.text.trim().length > 0}
      {@const typography = showText
        ? computeOverlayTypography(region.text, rect, overlayWidth, overlayHeight)
        : null}

      {#if bubbleZoomEnabled || showText}
        <div
          data-ai-bubble={bubbleZoomEnabled ? "true" : undefined}
          data-bubble-key={bubbleZoomEnabled ? key : undefined}
          data-bubble-idx={bubbleZoomEnabled ? String(idx) : undefined}
          data-bbox={bubbleZoomEnabled ? region.bbox.join(",") : undefined}
          data-role={role}
          class="pointer-events-none absolute flex items-center justify-center overflow-hidden text-center transition-[box-shadow,background-color,opacity] duration-150"
          style="{rectToPercentStyle(rect)} {showText && typography
            ? `${roleSurfaceStyle(role, isFocusedBubble)} padding: 2px 4px; font-size: ${typography.fontSizePx}px; line-height: ${typography.lineHeight};`
            : isFocusedBubble
              ? 'background-color: color-mix(in srgb, var(--accent) 14%, transparent); box-shadow: 0 0 0 2px var(--accent); border-radius: 0.5rem;'
              : 'background-color: color-mix(in srgb, var(--accent) 5%, transparent); border: 1.5px dashed color-mix(in srgb, var(--accent) 48%, transparent); border-radius: 0.5rem;'}"
        >
          {#if showText && typography}
            <span class="ai-bubble-text">
              {#each typography.lines as line, lineIdx (lineIdx)}
                <span class="block">{line}</span>
              {/each}
            </span>
          {/if}
        </div>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .ai-bubble-text {
    display: block;
    max-width: 100%;
    max-height: 100%;
    overflow: hidden;
  }
</style>
