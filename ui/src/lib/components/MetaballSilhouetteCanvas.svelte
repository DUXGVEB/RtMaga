<script lang="ts">
  import type { RectLike } from "../flexCardMotion";

  let {
    active = false,
    showProxyCard = false,
    pillOpacity = 1,
    silhouetteOpacity = 1,
    pillRect,
    proxyCardRect,
    sminKPx = 0,
    squircleRadiusPx = 22,
    cardTiltZDeg = 0,
    viewportWidth = 412,
    viewportHeight = 820,
  }: {
    active?: boolean;
    showProxyCard?: boolean;
    pillOpacity?: number;
    silhouetteOpacity?: number;
    pillRect: RectLike;
    proxyCardRect: RectLike;
    sminKPx?: number;
    squircleRadiusPx?: number;
    cardTiltZDeg?: number;
    viewportWidth?: number;
    viewportHeight?: number;
  } = $props();

  const clampedGroupOpacity = $derived(
    active ? Math.max(0, Math.min(1, silhouetteOpacity)).toFixed(3) : "0"
  );
  const clampedPillOpacity = $derived(
    showProxyCard ? "1" : Math.max(0, Math.min(1, pillOpacity)).toFixed(3)
  );
</script>

<div
  data-flex-metaball-pass1
  data-smin-k={Math.round(sminKPx)}
  data-viewport="{viewportWidth}x{viewportHeight}"
  aria-hidden="true"
  class="pointer-events-none fixed inset-0 z-[10]"
  style="
    visibility: {active ? 'visible' : 'hidden'};
    opacity: {clampedGroupOpacity};
    will-change: opacity;
  "
>
  <div
    class="absolute bg-black"
    style="
      left: 0;
      top: 0;
      width: {pillRect.width.toFixed(1)}px;
      height: {pillRect.height.toFixed(1)}px;
      border-radius: 9999px;
      opacity: {clampedPillOpacity};
      transform: translate3d({pillRect.left.toFixed(1)}px, {pillRect.top.toFixed(1)}px, 0);
    "
  ></div>
  {#if showProxyCard}
    <div
      class="absolute bg-black"
      style="
        left: 0;
        top: 0;
        width: {proxyCardRect.width.toFixed(1)}px;
        height: {proxyCardRect.height.toFixed(1)}px;
        border-radius: {Math.max(4, squircleRadiusPx).toFixed(1)}px;
        transform: translate3d({proxyCardRect.left.toFixed(1)}px, {proxyCardRect.top.toFixed(1)}px, 0) rotate({cardTiltZDeg.toFixed(2)}deg);
      "
    ></div>
  {/if}
</div>
