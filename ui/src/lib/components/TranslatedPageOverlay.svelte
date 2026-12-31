<script lang="ts">
  import {
    computeSafeCanvasSize,
    fitMeasuredBubbleText,
    hitTestBubbleLayer,
    projectBubbleLayer,
  } from "../aiTranslateHelpers";
  import type { OverlayMode, PageRenderJson } from "../types";

  let {
    render,
    overlayMode = "replace",
    maskOpacityPercent = 100,
    peekAllOriginal = false,
  }: {
    render: PageRenderJson;
    overlayMode?: OverlayMode;
    maskOpacityPercent?: number;
    peekAllOriginal?: boolean;
  } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let peekedLayerIds = $state<Record<number, boolean>>({});
  let viewportW = $state(0);
  let viewportH = $state(0);
  let inRenderBuffer = $state(true);

  const visible = $derived(!peekAllOriginal && overlayMode !== "original");

  function drawRoundedRect(
    ctx: CanvasRenderingContext2D,
    x: number,
    y: number,
    w: number,
    h: number,
    rx: number
  ) {
    const r = Math.min(rx, w / 2, h / 2);
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.lineTo(x + w - r, y);
    ctx.quadraticCurveTo(x + w, y, x + w, y + r);
    ctx.lineTo(x + w, y + h - r);
    ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
    ctx.lineTo(x + r, y + h);
    ctx.quadraticCurveTo(x, y + h, x, y + h - r);
    ctx.lineTo(x, y + r);
    ctx.quadraticCurveTo(x, y, x + r, y);
    ctx.closePath();
  }

  $effect(() => {
    const el = canvasEl;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      const rect = entries[0]?.contentRect;
      if (!rect) return;
      viewportW = Math.round(rect.width);
      viewportH = Math.round(rect.height);
    });
    ro.observe(el);
    let io: IntersectionObserver | null = null;
    if (typeof IntersectionObserver !== "undefined") {
      io = new IntersectionObserver(
        (entries) => {
          const entry = entries[0];
          if (entry) {
            inRenderBuffer = entry.isIntersecting;
          }
        },
        { rootMargin: "320px 0px" }
      );
      io.observe(el);
    }
    return () => {
      ro.disconnect();
      io?.disconnect();
      el.width = 0;
      el.height = 0;
    };
  });

  $effect(() => {
    const el = canvasEl;
    const currentRender = render;
    const isVis = visible;
    const activeInBuffer = inRenderBuffer;
    const alpha = Math.max(0.75, Math.min(1, maskOpacityPercent / 100));
    const peekMap = peekedLayerIds;
    const wCss = viewportW;
    const hCss = viewportH;

    if (!el) return;
    if (!activeInBuffer || !isVis || currentRender.layers.length === 0 || wCss <= 0 || hCss <= 0) {
      if (el.width !== 0 || el.height !== 0) {
        el.width = 0;
        el.height = 0;
      }
      return;
    }

    const dpr = typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1;
    const rafId = window.requestAnimationFrame(() => {
      const safe = computeSafeCanvasSize(wCss, hCss, dpr, 1280, 1_600_000);
      if (el.width !== safe.width || el.height !== safe.height) {
        el.width = safe.width;
        el.height = safe.height;
      }

      const ctx = el.getContext("2d");
      if (!ctx) return;

      ctx.setTransform(safe.scaleX, 0, 0, safe.scaleY, 0, 0);
      ctx.clearRect(0, 0, wCss, hCss);

      const fontFamily = '"Noto Sans", "Inter", "Roboto", system-ui, sans-serif';
      const measureAtFont = (text: string, px: number): number => {
        ctx.font = `700 ${px.toFixed(1)}px ${fontFamily}`;
        return ctx.measureText(text).width;
      };

      for (const layer of currentRender.layers) {
        if (peekMap[layer.id]) continue;
        const rect = projectBubbleLayer(layer, currentRender, wCss, hCss);

        ctx.save();
        ctx.globalAlpha = alpha;
        ctx.fillStyle = layer.mask.fill || "#FFFFFF";
        drawRoundedRect(ctx, rect.maskX, rect.maskY, rect.maskW, rect.maskH, rect.maskRx);
        ctx.fill();
        ctx.restore();

        if (layer.lines.length === 0 && !layer.translated) continue;

        const fitted = fitMeasuredBubbleText(
          layer.lines,
          layer.translated,
          rect.textW,
          rect.textH,
          rect.fontPx,
          layer.lineHeight || 1.22,
          measureAtFont
        );
        if (fitted.lines.length === 0) continue;

        ctx.save();
        ctx.beginPath();
        ctx.rect(rect.maskX, rect.maskY, rect.maskW, rect.maskH);
        ctx.clip();

        ctx.font = `700 ${fitted.fontPx.toFixed(1)}px ${fontFamily}`;
        ctx.textBaseline = "middle";
        ctx.textAlign = layer.align === "left" ? "left" : "center";
        ctx.lineJoin = "round";

        const totalTextH = fitted.lines.length * fitted.lineHeightPx;
        const boxCenterY = rect.textY + rect.textH * 0.5;
        let cursorY = boxCenterY - totalTextH * 0.5 + fitted.lineHeightPx * 0.5;
        const drawX = layer.align === "left" ? rect.textX + 2 : rect.textX + rect.textW * 0.5;
        const strokeW = Math.min(rect.strokePx, fitted.fontPx * 0.16);

        for (const line of fitted.lines) {
          if (strokeW > 0.25 && layer.stroke) {
            ctx.lineWidth = strokeW;
            ctx.strokeStyle = layer.stroke;
            ctx.strokeText(line, drawX, cursorY);
          }
          ctx.fillStyle = layer.color || "#111111";
          ctx.fillText(line, drawX, cursorY);
          cursorY += fitted.lineHeightPx;
        }
        ctx.restore();
      }
    });

    return () => {
      window.cancelAnimationFrame(rafId);
    };
  });

  function handleCanvasClick(e: MouseEvent) {
    if (overlayMode !== "peek_bilingual" || !canvasEl || !visible) return;
    const rect = canvasEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const nx = (e.clientX - rect.left) / rect.width;
    const ny = (e.clientY - rect.top) / rect.height;
    const hit = hitTestBubbleLayer(render, nx, ny);
    if (!hit) return;
    e.stopPropagation();
    peekedLayerIds = {
      ...peekedLayerIds,
      [hit.id]: !peekedLayerIds[hit.id],
    };
  }
</script>
<canvas
  bind:this={canvasEl}
  onclick={handleCanvasClick}
  data-ai-overlay="true"
  data-layer-count={render.layers.length}
  aria-hidden="true"
  class="absolute inset-0 z-[5] h-full w-full {overlayMode === 'peek_bilingual' && visible
    ? 'pointer-events-auto cursor-pointer'
    : 'pointer-events-none'}"
></canvas>
