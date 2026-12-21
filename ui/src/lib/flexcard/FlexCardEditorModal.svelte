<script lang="ts">
  import { Download, Moon, Share2, Sun, X } from "lucide-svelte";
  import { untrack } from "svelte";
  import { api } from "../api";
  import RangeSlider from "../components/RangeSlider.svelte";
  import {
    backdropFade,
    glassSheet,
    glassSheetOut,
    modalDismiss,
    modalScale,
    pressable,
  } from "../motion";
  import { bodyPortal } from "../portal";
  import { router } from "../stores/router.svelte";
  import { toasts } from "../stores/toast.svelte";
  import FlexCard from "./FlexCard.svelte";
  import { getQrSvg } from "../qr";
  import { renderFlexCardPng } from "./renderFlexCardPng";
  import type {
    FlexCardData,
    FlexCardHotspot,
    FlexCardMode,
    FlexCardVisibility,
  } from "./types";

  interface OriginRect {
    x: number;
    y: number;
    width: number;
    height: number;
  }

  let {
    open,
    initialData,
    originRect = null,
    onClose,
    onOpenQr,
  }: {
    open: boolean;
    initialData: FlexCardData;
    originRect?: OriginRect | null;
    onClose: () => void;
    onOpenQr?: () => void;
  } = $props();

  let data = $state<FlexCardData>(untrack(() => ({ ...initialData, tags: [...initialData.tags] })));
  let wasOpen = false;
  let mode = $state<FlexCardMode>("dark");
  let qrSvg = $state("");
  let activeSpot = $state<FlexCardHotspot | null>(null);
  let saving = $state(false);
  let openedAtMs = 0;
  let visibility = $state<FlexCardVisibility>({
    cover: true,
    genre: true,
    tags: true,
    desc: true,
    stats: true,
    qr: true,
    progress: true,
  });

  $effect(() => {
    void originRect;
    if (open && !wasOpen) {
      wasOpen = true;
      openedAtMs = typeof performance !== "undefined" ? performance.now() : Date.now();
      untrack(() => {
        data = { ...initialData, tags: [...initialData.tags] };
        activeSpot = null;
      });
    } else if (!open && wasOpen) {
      wasOpen = false;
      activeSpot = null;
    }
  });

  $effect(() => {
    if (!open) return;
    let cancelled = false;
    void getQrSvg(data.url).then((svg) => {
      if (!cancelled) qrSvg = svg;
    });
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    if (!open) return;
    return router.registerBackInterceptor(() => {
      if (activeSpot) {
        activeSpot = null;
        return true;
      }
      if (open) {
        onClose();
        return true;
      }
      return false;
    });
  });

  async function handleSavePng() {
    if (saving) return;
    saving = true;
    try {
      const pngBase64 = await renderFlexCardPng(data, mode, qrSvg, visibility);
      const saved = await api.saveFlexcardImage(pngBase64, data.title);
      toasts.push(saved.fileName || "Saved", "success", 2200);
    } catch {
      toasts.push("Save failed", "error", 2400);
    } finally {
      saving = false;
    }
  }

  async function handleShareLink() {
    const shareText = data.url || data.title;
    try {
      if (typeof navigator !== "undefined" && typeof navigator.share === "function") {
        await navigator.share({ title: data.title, url: data.url });
        return;
      }
      await navigator.clipboard.writeText(shareText);
      toasts.push("Copied", "info", 1800);
    } catch {
    }
  }
</script>{#if open}
  <div use:bodyPortal={{ zIndex: 80 }} class="fixed inset-0 flex flex-col items-center justify-center p-4">
    <button
      type="button"
      aria-label="Close"
      in:backdropFade|local={{ duration: 240 }}
      out:backdropFade|local={{ duration: 200 }}
      onclick={(e) => {
        const now = typeof performance !== "undefined" ? performance.now() : Date.now();
        if (e.detail !== 0 && now - openedAtMs < 180) return;
        if (activeSpot) {
          activeSpot = null;
        } else {
          onClose();
        }
      }}
      class="modal-backdrop modal-backdrop-blur fixed inset-0"
    ></button>

    <div
      role="dialog"
      aria-modal="true"
      in:modalScale|local={{ duration: 400, start: 0.9, y: 18 }}
      out:modalDismiss|local={{ duration: 240, start: 0.93, y: 12 }}
      class="relative z-10 flex w-full max-w-[520px] flex-col items-center gap-3"
    >
      <div class="w-full">
        <FlexCard
          {data}
          {mode}
          {qrSvg}
          interactive
          {activeSpot}
          {visibility}
          onSpotClick={(spot) => {
            activeSpot = activeSpot === spot ? null : spot;
          }}
          onQrClick={onOpenQr}
        />
      </div>

      <p
        class="h-4 text-[11px] font-medium text-white/75 transition-opacity duration-150"
        class:opacity-0={Boolean(activeSpot)}
      >
        Chạm vào từng vùng trên thẻ để chỉnh
      </p>

      <div class="glass-strong flex items-center gap-1.5 rounded-full px-2.5 py-1.5">
        <button
          type="button"
          use:pressable
          onclick={() => (mode = mode === "dark" ? "light" : "dark")}
          aria-label="Toggle theme"
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style="color: var(--text);"
        >
          {#if mode === "dark"}
            <Sun size={17} />
          {:else}
            <Moon size={17} />
          {/if}
        </button>

        <button
          type="button"
          use:pressable
          disabled={saving}
          onclick={() => void handleSavePng()}
          aria-label="Save PNG"
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full disabled:opacity-50"
          style="color: var(--text);"
        >
          <Download size={17} />
        </button>

        <button
          type="button"
          use:pressable
          onclick={() => void handleShareLink()}
          aria-label="Share link"
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style="color: var(--text);"
        >
          <Share2 size={17} />
        </button>

        <button
          type="button"
          use:pressable
          onclick={onClose}
          aria-label="Close"
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style="color: var(--text);"
        >
          <X size={18} />
        </button>
      </div>
    </div>

    {#if activeSpot}
      <div
        in:glassSheet|local
        out:glassSheetOut|local
        class="glass-sheet fixed right-0 bottom-0 left-0 z-20 mx-auto w-full max-w-[520px] p-4"
        style="padding-bottom: calc(16px + var(--safe-bottom));"
      >
        <div class="mb-3 flex items-center justify-between">
          <span class="text-[12px] font-bold uppercase tracking-wider" style="color: var(--text-muted);">
            {activeSpot}
          </span>
          <button
            type="button"
            use:pressable
            onclick={() => (activeSpot = null)}
            class="press-spring flex h-7 w-7 items-center justify-center rounded-full"
            style="color: var(--text-muted);"
          >
            <X size={16} />
          </button>
        </div>

        {#if activeSpot === "cover"}
          <div class="flex items-center justify-between gap-2">
            <button
              type="button"
              use:pressable
              onclick={() => (visibility.cover = !visibility.cover)}
              class="btn-secondary press-spring h-9 rounded-[12px] px-3 text-[12px]"
            >
              {visibility.cover ? "Ẩn ảnh bìa" : "Hiện ảnh bìa"}
            </button>
            <button
              type="button"
              use:pressable
              onclick={() => (mode = mode === "dark" ? "light" : "dark")}
              class="btn-secondary press-spring h-9 rounded-[12px] px-3 text-[12px]"
            >
              {mode === "dark" ? "Nền sáng" : "Nền tối"}
            </button>
          </div>
        {:else if activeSpot === "genre"}
          <div class="flex items-center gap-2">
            <input
              type="text"
              bind:value={data.genre}
              class="inset-field h-9 min-w-0 flex-1 rounded-[10px] px-3 text-[13px]"
              style="color: var(--text);"
            />
            <button
              type="button"
              use:pressable
              onclick={() => (visibility.genre = !visibility.genre)}
              class="btn-secondary press-spring h-9 rounded-[10px] px-3 text-[12px]"
            >
              {visibility.genre ? "Ẩn" : "Hiện"}
            </button>
          </div>
        {:else if activeSpot === "meta"}
          <div class="grid grid-cols-2 gap-2">
            <input
              type="text"
              bind:value={data.source}
              placeholder="Source"
              class="inset-field h-9 rounded-[10px] px-3 text-[13px]"
              style="color: var(--text);"
            />
            <input
              type="text"
              bind:value={data.status}
              placeholder="Status"
              class="inset-field h-9 rounded-[10px] px-3 text-[13px]"
              style="color: var(--text);"
            />
          </div>
        {:else if activeSpot === "title"}
          <input
            type="text"
            bind:value={data.title}
            class="inset-field h-9 w-full rounded-[10px] px-3 text-[13px]"
            style="color: var(--text);"
          />
        {:else if activeSpot === "author"}
          <input
            type="text"
            bind:value={data.author}
            class="inset-field h-9 w-full rounded-[10px] px-3 text-[13px]"
            style="color: var(--text);"
          />
        {:else if activeSpot === "tags"}
          <div class="flex items-center gap-2">
            <input
              type="text"
              value={data.tags.join(", ")}
              oninput={(e) => {
                data.tags = e.currentTarget.value
                  .split(",")
                  .map((s) => s.trim())
                  .filter(Boolean);
              }}
              class="inset-field h-9 min-w-0 flex-1 rounded-[10px] px-3 text-[13px]"
              style="color: var(--text);"
            />
            <button
              type="button"
              use:pressable
              onclick={() => (visibility.tags = !visibility.tags)}
              class="btn-secondary press-spring h-9 rounded-[10px] px-3 text-[12px]"
            >
              {visibility.tags ? "Ẩn" : "Hiện"}
            </button>
          </div>
        {:else if activeSpot === "desc"}
          <div class="flex flex-col gap-2">
            <textarea
              rows="2"
              bind:value={data.description}
              class="inset-field w-full rounded-[10px] p-2.5 text-[13px]"
              style="color: var(--text);"
            ></textarea>
            <button
              type="button"
              use:pressable
              onclick={() => (visibility.desc = !visibility.desc)}
              class="btn-secondary press-spring h-8 self-end rounded-[10px] px-3 text-[12px]"
            >
              {visibility.desc ? "Ẩn mô tả" : "Hiện mô tả"}
            </button>
          </div>
        {:else if activeSpot === "stats"}
          <div class="flex flex-col gap-2">
            <div class="grid grid-cols-3 gap-2">
              <input
                type="text"
                bind:value={data.chapters}
                class="inset-field h-9 rounded-[10px] px-2.5 text-[13px]"
                style="color: var(--text);"
              />
              <input
                type="text"
                bind:value={data.rating}
                class="inset-field h-9 rounded-[10px] px-2.5 text-[13px]"
                style="color: var(--text);"
              />
              <input
                type="text"
                bind:value={data.views}
                class="inset-field h-9 rounded-[10px] px-2.5 text-[13px]"
                style="color: var(--text);"
              />
            </div>
            <button
              type="button"
              use:pressable
              onclick={() => (visibility.stats = !visibility.stats)}
              class="btn-secondary press-spring h-8 self-end rounded-[10px] px-3 text-[12px]"
            >
              {visibility.stats ? "Ẩn thống kê" : "Hiện thống kê"}
            </button>
          </div>
        {:else if activeSpot === "foot"}
          <div class="flex items-center gap-2">
            <input
              type="text"
              bind:value={data.url}
              class="inset-field h-9 min-w-0 flex-1 rounded-[10px] px-3 text-[13px]"
              style="color: var(--text);"
            />
            <button
              type="button"
              use:pressable
              onclick={() => (visibility.qr = !visibility.qr)}
              class="btn-secondary press-spring h-9 rounded-[10px] px-3 text-[12px]"
            >
              {visibility.qr ? "Ẩn QR" : "Hiện QR"}
            </button>
          </div>
        {:else if activeSpot === "progress"}
          <div class="flex items-center gap-3">
            <RangeSlider
              min={0}
              max={100}
              step={1}
              value={data.progress}
              ariaLabel="Progress"
              onInput={(v) => (data.progress = v)}
              class="min-w-0 flex-1"
            />
            <button
              type="button"
              use:pressable
              onclick={() => (visibility.progress = !visibility.progress)}
              class="btn-secondary press-spring h-8 rounded-[10px] px-3 text-[12px]"
            >
              {visibility.progress ? "Ẩn" : "Hiện"}
            </button>
          </div>
        {/if}
      </div>
    {/if}
  </div>
{/if}
