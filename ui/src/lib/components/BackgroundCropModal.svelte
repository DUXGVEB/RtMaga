<script lang="ts">
  import { Check, X, ZoomIn } from "lucide-svelte";
  import { bgMediaUrl, computeCropGeometry } from "../backgroundMedia";
  import type { FullDictionary } from "../i18n";
  import { backdropFade, modalDismiss, modalScale, pressable } from "../motion";
  import { bodyPortal } from "../portal";
  import { router } from "../stores/router.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";
  import RangeSlider from "./RangeSlider.svelte";

  let {
    open,
    stagingName,
    t,
    busy = false,
    onCancel,
    onApply,
  }: {
    open: boolean;
    stagingName: string | null;
    t: FullDictionary;
    busy?: boolean;
    onCancel: () => void;
    onApply: (croppedBase64: string) => void;
  } = $props();

  let imgEl = $state<HTMLImageElement | null>(null);
  let frameEl = $state<HTMLDivElement | null>(null);
  let naturalW = $state(0);
  let naturalH = $state(0);
  let frameW = $state(240);
  let frameH = $state(420);
  let zoom = $state(1);
  let offsetX = $state(0);
  let offsetY = $state(0);
  let exporting = $state(false);
  let imageReady = $state(false);

  const activePointers = new Map<number, { x: number; y: number }>();
  let dragStartX = 0;
  let dragStartY = 0;
  let dragOriginOffsetX = 0;
  let dragOriginOffsetY = 0;
  let pinchStartDist = 0;
  let pinchStartZoom = 1;

  const imageUrl = $derived(stagingName ? bgMediaUrl("staging", stagingName) : "");

  const viewportAspect = $derived.by(() => {
    if (typeof window === "undefined" || window.innerHeight <= 0) return 9 / 19.5;
    return Math.max(0.38, Math.min(2.2, window.innerWidth / window.innerHeight));
  });

  const geometry = $derived(
    computeCropGeometry(
      naturalW || 1,
      naturalH || 1,
      frameW,
      frameH,
      zoom,
      offsetX,
      offsetY
    )
  );

  $effect(() => {
    void stagingName;
    void open;
    zoom = 1;
    offsetX = 0;
    offsetY = 0;
    naturalW = 0;
    naturalH = 0;
    imageReady = false;
    activePointers.clear();
  });

  $effect(() => {
    if (!open || !frameEl) return;
    const updateSize = () => {
      if (!frameEl) return;
      const rect = frameEl.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        frameW = rect.width;
        frameH = rect.height;
      }
    };
    updateSize();
    const ro = new ResizeObserver(updateSize);
    ro.observe(frameEl);
    return () => ro.disconnect();
  });

  $effect(() => {
    if (!open) return;
    return router.registerBackInterceptor(() => {
      if (open && !busy && !exporting) {
        onCancel();
        return true;
      }
      return true;
    });
  });

  function pointerDistance(): number {
    const pts = Array.from(activePointers.values());
    if (pts.length < 2) return 0;
    return Math.hypot(pts[0].x - pts[1].x, pts[0].y - pts[1].y);
  }

  function onPointerDown(e: PointerEvent) {
    if (!imageReady || busy || exporting) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (activePointers.size === 1) {
      dragStartX = e.clientX;
      dragStartY = e.clientY;
      dragOriginOffsetX = geometry.offsetX;
      dragOriginOffsetY = geometry.offsetY;
    } else if (activePointers.size === 2) {
      pinchStartDist = pointerDistance();
      pinchStartZoom = zoom;
    }
  }

  function onPointerMove(e: PointerEvent) {
    if (!activePointers.has(e.pointerId)) return;
    activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });

    if (activePointers.size === 1) {
      const nextX = dragOriginOffsetX + (e.clientX - dragStartX);
      const nextY = dragOriginOffsetY + (e.clientY - dragStartY);
      const clamped = computeCropGeometry(naturalW, naturalH, frameW, frameH, zoom, nextX, nextY);
      offsetX = clamped.offsetX;
      offsetY = clamped.offsetY;
    } else if (activePointers.size >= 2 && pinchStartDist > 1) {
      const dist = pointerDistance();
      const nextZoom = Math.max(1, Math.min(3.5, pinchStartZoom * (dist / pinchStartDist)));
      const clamped = computeCropGeometry(
        naturalW,
        naturalH,
        frameW,
        frameH,
        nextZoom,
        offsetX,
        offsetY
      );
      zoom = nextZoom;
      offsetX = clamped.offsetX;
      offsetY = clamped.offsetY;
    }
  }

  function onPointerUp(e: PointerEvent) {
    activePointers.delete(e.pointerId);
    if (activePointers.size === 1) {
      const remaining = Array.from(activePointers.values())[0];
      dragStartX = remaining.x;
      dragStartY = remaining.y;
      dragOriginOffsetX = geometry.offsetX;
      dragOriginOffsetY = geometry.offsetY;
    }
  }

  function onZoomSlider(val: number) {
    const nextZoom = Math.max(1, Math.min(3.5, val));
    const clamped = computeCropGeometry(
      naturalW,
      naturalH,
      frameW,
      frameH,
      nextZoom,
      offsetX,
      offsetY
    );
    zoom = nextZoom;
    offsetX = clamped.offsetX;
    offsetY = clamped.offsetY;
  }

  function handleApply() {
    if (!imgEl || !imageReady || exporting || busy) return;
    exporting = true;
    try {
      const g = computeCropGeometry(naturalW, naturalH, frameW, frameH, zoom, offsetX, offsetY);
      const dpr = Math.min(window.devicePixelRatio || 2, 3);
      const desiredLong = Math.min(
        2160,
        Math.max(
          Math.round(Math.max(window.innerWidth, window.innerHeight) * dpr),
          1280
        )
      );
      const cropLong = Math.max(g.sw, g.sh);
      const scaleOut = Math.min(1, desiredLong / Math.max(1, cropLong));
      const outW = Math.max(1, Math.round(g.sw * scaleOut));
      const outH = Math.max(1, Math.round(g.sh * scaleOut));

      const canvas = document.createElement("canvas");
      canvas.width = outW;
      canvas.height = outH;
      const ctx = canvas.getContext("2d");
      if (!ctx) {
        exporting = false;
        return;
      }
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(imgEl, g.sx, g.sy, g.sw, g.sh, 0, 0, outW, outH);
      const dataUrl = canvas.toDataURL("image/jpeg", 0.92);
      const base64 = dataUrl.split(",")[1] ?? "";
      onApply(base64);
    } finally {
      exporting = false;
    }
  }
</script>

{#if open && stagingName}
  <div
    use:bodyPortal={{ zIndex: 75 }}
    class="fixed inset-0 flex flex-col items-center justify-center p-4"
    style="padding-top: max(16px, var(--safe-top)); padding-bottom: max(16px, var(--safe-bottom));"
  >
    <div transition:backdropFade|local class="modal-backdrop fixed inset-0"></div>

    <div
      role="dialog"
      aria-modal="true"
      aria-label={t.bgCropTitle}
      in:modalScale|local
      out:modalDismiss|local
      class="glass-dialog relative z-10 flex max-h-[92dvh] w-full max-w-[380px] flex-col gap-3.5 overflow-hidden rounded-[26px] p-4"
    >
      <div class="flex items-center justify-between gap-2">
        <h2 class="text-[16px] font-bold" style="color: var(--text);">
          {t.bgCropTitle}
        </h2>
        <button
          type="button"
          use:pressable
          disabled={busy || exporting}
          onclick={onCancel}
          aria-label={t.cancel}
          class="press-spring flex h-8 w-8 items-center justify-center rounded-full disabled:opacity-45"
          style="color: var(--text-muted);"
        >
          <X size={18} />
        </button>
      </div>

      <div class="flex min-h-0 flex-1 items-center justify-center">
        <div
          bind:this={frameEl}
          role="application"
          aria-label={t.bgCropTitle}
          onpointerdown={onPointerDown}
          onpointermove={onPointerMove}
          onpointerup={onPointerUp}
          onpointercancel={onPointerUp}
          class="relative max-h-[58dvh] w-full overflow-hidden rounded-[20px] border-2 touch-none select-none"
          style="aspect-ratio: {viewportAspect}; max-width: min(100%, calc(58dvh * {viewportAspect})); border-color: var(--text); background-color: var(--surface-inset);"
        >
          {#if imageUrl}
            <img
              bind:this={imgEl}
              src={imageUrl}
              alt=""
              crossorigin="anonymous"
              draggable="false"
              onload={() => {
                if (!imgEl) return;
                naturalW = imgEl.naturalWidth;
                naturalH = imgEl.naturalHeight;
                imageReady = naturalW > 0 && naturalH > 0;
              }}
              class="pointer-events-none absolute top-1/2 left-1/2 max-w-none select-none {imageReady
                ? 'opacity-100'
                : 'opacity-0'}"
              style="width: {geometry.displayW}px; height: {geometry.displayH}px; transform: translate3d(calc(-50% + {geometry.offsetX}px), calc(-50% + {geometry.offsetY}px), 0);"
            />
          {/if}

          {#if !imageReady}
            <div class="absolute inset-0 flex items-center justify-center">
              <LatticeLoader size="sm" />
            </div>
          {/if}

          <div class="pointer-events-none absolute inset-0 grid grid-cols-3 grid-rows-3 opacity-35">
            <div class="border-r border-b border-white/60"></div>
            <div class="border-r border-b border-white/60"></div>
            <div class="border-b border-white/60"></div>
            <div class="border-r border-b border-white/60"></div>
            <div class="border-r border-b border-white/60"></div>
            <div class="border-b border-white/60"></div>
            <div class="border-r border-white/60"></div>
            <div class="border-r border-white/60"></div>
            <div></div>
          </div>
        </div>
      </div>

      <div class="flex items-center gap-2.5 px-1">
        <ZoomIn size={15} class="shrink-0" style="color: var(--text-muted);" aria-hidden="true" />
        <RangeSlider
          min={1}
          max={3.5}
          step={0.02}
          value={zoom}
          instantTouch={true}
          ariaLabel={t.bgCropZoomLabel}
          onInput={(val) => onZoomSlider(val)}
          class="w-full"
        />
        <span class="w-10 text-right text-[12px] font-semibold tabular-nums" style="color: var(--text-muted);">
          {zoom.toFixed(1)}×
        </span>
      </div>

      <div class="grid grid-cols-2 gap-2.5">
        <button
          type="button"
          use:pressable
          disabled={busy || exporting}
          onclick={onCancel}
          class="btn-secondary press-spring h-11 rounded-[14px] px-4 text-[13.5px] disabled:opacity-45"
        >
          {t.cancel}
        </button>
        <button
          type="button"
          use:pressable
          disabled={!imageReady || busy || exporting}
          onclick={handleApply}
          class="btn-primary press-spring h-11 rounded-[14px] px-4 text-[13.5px] disabled:opacity-45"
        >
          {#if busy || exporting}
            <LatticeLoader size="xs" tone="inherit" />
          {:else}
            <Check size={15} strokeWidth={2.2} />
            <span>{t.bgCropApply}</span>
          {/if}
        </button>
      </div>
    </div>
  </div>
{/if}
