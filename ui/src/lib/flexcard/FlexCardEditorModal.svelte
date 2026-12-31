<script lang="ts">
  import { Download, Loader2, Moon, Share2, SlidersHorizontal, Sun, X } from "lucide-svelte";
  import { onDestroy, untrack } from "svelte";
  import { api } from "../api";
  import RangeSlider from "../components/RangeSlider.svelte";
  import {
    backdropFade,
    modalDismiss,
    modalScale,
    pressable,
  } from "../motion";
  import { bodyPortal } from "../portal";
  import {
    clamp,
    computeMorphContentMetrics,
    createMorphSpringSet,
    lerp,
    registerSpringDriver,
    Spring,
    SPRING_PRESETS,
    type SpringDriverHandle,
  } from "../springEngine";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import FlexCard from "./FlexCard.svelte";
  import { getQrSvg } from "../qr";
  import { renderFlexCardPng } from "./renderFlexCardPng";
  import {
    createDefaultFlexCardLayout,
    createDefaultFlexCardVisibility,
    type FlexCardData,
    type FlexCardInlineField,
    type FlexCardLayout,
    type FlexCardMode,
    type FlexCardVisibility,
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
    onOpenQr?: (url?: string) => void;
  } = $props();

  const t = $derived(settingsStore.t);
  let data = $state<FlexCardData>(untrack(() => ({ ...initialData, tags: [...initialData.tags] })));
  let wasOpen = false;
  let mode = $state<FlexCardMode>(untrack(() => settingsStore.resolvedTheme));
  let qrSvg = $state("");
  let editingField = $state<FlexCardInlineField | null>(null);
  let layoutEditMode = $state(false);
  let layout = $state<FlexCardLayout>(createDefaultFlexCardLayout());
  let saving = $state(false);
  let openedAtMs = 0;
  let visibility = $state<FlexCardVisibility>(createDefaultFlexCardVisibility());

  let settingsWrapEl = $state<HTMLDivElement | null>(null);
  let settingsInnerEl = $state<HTMLDivElement | null>(null);
  let settingsTriggerEl = $state<HTMLButtonElement | null>(null);

  const settingsMorph = createMorphSpringSet(0);
  const spTriggerBounce = new Spring(1);
  let settingsDriver: SpringDriverHandle | null = null;
  let settingsWasClosing = false;
  let settingsBounceTriggered = false;

  function renderSettingsMorphFrame() {
    if (!settingsWrapEl || !settingsInnerEl) return;
    const { pW, pH, pAvg } = settingsMorph.progress();
    const visible = layoutEditMode || pAvg > 0.008;
    const interactive = layoutEditMode && pAvg > 0.45;

    settingsWrapEl.style.visibility = visible ? "visible" : "hidden";
    settingsWrapEl.style.pointerEvents = interactive ? "auto" : "none";

    const sx = clamp(lerp(0.92, 1, pW), 0.9, 1.02);
    const sy = clamp(lerp(0.86, 1, pH), 0.84, 1.03);
    const ty = (1 - clamp(pH, 0, 1.06)) * -10;
    const { opacity } = computeMorphContentMetrics(pAvg, layoutEditMode);

    settingsInnerEl.style.transform = `translate3d(0, ${ty.toFixed(2)}px, 0) scale3d(${sx.toFixed(4)}, ${sy.toFixed(4)}, 1)`;
    settingsInnerEl.style.opacity = opacity.toFixed(3);

    if (settingsTriggerEl) {
      const s = spTriggerBounce.x;
      settingsTriggerEl.style.transform =
        Math.abs(s - 1) > 0.001 ? `scale3d(${s.toFixed(4)}, ${s.toFixed(4)}, 1)` : "";
    }
  }

  function ensureSettingsDriver() {
    if (settingsDriver) return;
    settingsDriver = registerSpringDriver({
      step(fixedDt) {
        settingsMorph.step(fixedDt, layoutEditMode);
        spTriggerBounce.step(
          fixedDt,
          SPRING_PRESETS.closeBounce.stiffness,
          SPRING_PRESETS.closeBounce.dampingRatio
        );
        if (
          settingsWasClosing &&
          !settingsBounceTriggered &&
          settingsMorph.spH.x < 0.08 &&
          settingsMorph.spH.v < -0.5
        ) {
          settingsBounceTriggered = true;
          spTriggerBounce.v = -2.2;
        }
      },
      render: renderSettingsMorphFrame,
      isSettled() {
        return (
          settingsMorph.isSettled(0.0005, 0.002) &&
          spTriggerBounce.isSettled(0.0005, 0.002)
        );
      },
      onSettle() {
        settingsMorph.snap(layoutEditMode ? 1 : 0);
        spTriggerBounce.snap(1);
        renderSettingsMorphFrame();
      },
    });
  }

  $effect(() => {
    if (!open) {
      settingsDriver?.destroy();
      settingsDriver = null;
      settingsWasClosing = false;
      settingsBounceTriggered = false;
      settingsMorph.snap(0);
      spTriggerBounce.snap(1);
      return;
    }
    if (!settingsInnerEl) return;
    ensureSettingsDriver();
    renderSettingsMorphFrame();
  });

  $effect(() => {
    if (!open) return;
    const isOpen = layoutEditMode;
    untrack(() => {
      ensureSettingsDriver();
      settingsMorph.setTarget(isOpen ? 1 : 0);
      if (isOpen) {
        settingsWasClosing = false;
        spTriggerBounce.target = 1;
        settingsDriver?.wake();
      } else {
        if (
          typeof document !== "undefined" &&
          document.activeElement instanceof HTMLElement &&
          settingsWrapEl?.contains(document.activeElement)
        ) {
          document.activeElement.blur();
          settingsTriggerEl?.focus({ preventScroll: true });
        }
        settingsWasClosing = settingsMorph.spH.x > 0.1;
        settingsBounceTriggered = false;
        settingsDriver?.wake();
      }
    });
  });

  onDestroy(() => {
    settingsDriver?.destroy();
    settingsDriver = null;
  });

  const editingFieldLabel = $derived.by(() => {
    switch (editingField) {
      case "genre":
        return t.flexCardSpotGenre;
      case "source":
        return t.flexCardSourcePlaceholder;
      case "status":
        return t.flexCardStatusPlaceholder;
      case "title":
        return t.flexCardSpotTitle;
      case "author":
        return t.flexCardAuthorLabel;
      case "tags":
        return t.flexCardSpotTags;
      case "desc":
        return t.flexCardSpotDesc;
      case "chapters":
        return t.flexCardChaptersLabel;
      case "rating":
        return t.flexCardRatingLabel;
      case "views":
        return t.flexCardViewsLabel;
      case "url":
        return t.flexCardSpotFooter;
      default:
        return "";
    }
  });

  function finishInlineEdit() {
    if (typeof document !== "undefined" && document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    editingField = null;
  }

  const visibilityItems = $derived<Array<{ key: keyof FlexCardVisibility; label: string }>>([
    { key: "cover", label: t.flexCardSpotCover },
    { key: "genre", label: t.flexCardSpotGenre },
    { key: "tags", label: t.flexCardSpotTags },
    { key: "desc", label: t.flexCardSpotDesc },
    { key: "stats", label: t.flexCardSpotStats },
    { key: "qr", label: t.flexCardSpotQr },
    { key: "progress", label: t.flexCardSpotProgress },
  ]);

  $effect(() => {
    void originRect;
    if (open && !wasOpen) {
      wasOpen = true;
      openedAtMs = typeof performance !== "undefined" ? performance.now() : Date.now();
      untrack(() => {
        data = { ...initialData, tags: [...initialData.tags] };
        mode = settingsStore.resolvedTheme;
        layout = createDefaultFlexCardLayout();
        visibility = createDefaultFlexCardVisibility();
        layoutEditMode = false;
        editingField = null;
      });
    } else if (!open && wasOpen) {
      wasOpen = false;
      layoutEditMode = false;
      editingField = null;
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
      if (editingField) {
        if (typeof document !== "undefined" && document.activeElement instanceof HTMLElement) {
          document.activeElement.blur();
        }
        editingField = null;
        return true;
      }
      if (layoutEditMode) {
        layoutEditMode = false;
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
      const pngBase64 = await renderFlexCardPng(data, mode, qrSvg, visibility, layout, {
        authorLabel: t.flexCardAuthorLabel,
        chaptersLabel: t.flexCardChaptersLabel,
        ratingLabel: t.flexCardRatingLabel,
        viewsLabel: t.flexCardViewsLabel,
        scanToRead: t.flexCardScanToRead,
        readNow: t.flexCardReadNow,
      });
      await api.saveFlexcardImage(pngBase64, data.title);
      toasts.push(t.flexCardSavedToast, "success", 2200);
    } catch {
      toasts.push(t.flexCardSaveFailedToast, "error", 2400);
    } finally {
      saving = false;
    }
  }

  function copyViaTextarea(text: string): boolean {
    if (typeof document === "undefined") return false;
    const el = document.createElement("textarea");
    el.value = text;
    el.setAttribute("readonly", "");
    el.style.position = "fixed";
    el.style.opacity = "0";
    el.style.pointerEvents = "none";
    document.body.appendChild(el);
    el.focus();
    el.select();
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch {
      ok = false;
    } finally {
      document.body.removeChild(el);
    }
    return ok;
  }

  async function handleShareLink() {
    const shareText = data.url || data.title;
    if (!shareText) return;
    const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (isTauri) {
      try {
        await api.shareText(data.title, shareText);
        return;
      } catch {
      }
    } else if (typeof navigator !== "undefined" && typeof navigator.share === "function") {
      try {
        await navigator.share({ title: data.title, url: data.url });
        return;
      } catch (err) {
        if (err instanceof DOMException && err.name === "AbortError") return;
      }
    }
    try {
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(shareText);
        toasts.push(t.copiedToast, "info", 1800);
        return;
      }
    } catch {
    }
    if (copyViaTextarea(shareText)) {
      toasts.push(t.copiedToast, "info", 1800);
      return;
    }
    toasts.push(t.flexCardShareFailedToast, "error", 2200);
  }
</script>{#if open}
  <div
    use:bodyPortal={{ zIndex: 80 }}
    class="fixed inset-0 flex flex-col items-center justify-center px-1.5 py-3"
    style="padding-top: calc(12px + var(--safe-top)); padding-bottom: calc(12px + var(--safe-bottom) + var(--ime-bottom)); overscroll-behavior: none;"
  >
    <button
      type="button"
      aria-label="Close"
      in:backdropFade|local={{ duration: 240 }}
      out:backdropFade|local={{ duration: 200 }}
      ontouchmove={(e) => e.preventDefault()}
      onclick={(e) => {
        const now = typeof performance !== "undefined" ? performance.now() : Date.now();
        if (e.detail !== 0 && now - openedAtMs < 180) return;
        if (editingField) {
          finishInlineEdit();
        } else if (layoutEditMode) {
          layoutEditMode = false;
        } else {
          onClose();
        }
      }}
      class="modal-backdrop modal-backdrop-blur fixed inset-0"
      style="transform: translateZ(0); contain: strict; touch-action: none;"
    ></button>

    <div
      role="dialog"
      aria-modal="true"
      in:modalScale|local={{ duration: 400, start: 0.9, y: 18 }}
      out:modalDismiss|local={{ duration: 240, start: 0.93, y: 12 }}
      class="flexcard-modal-dialog relative z-10 flex max-h-full w-full max-w-[536px] flex-col items-center gap-2.5 px-2 py-2"
    >
      <div class="w-full shrink-0">
        <FlexCard
          {data}
          {mode}
          {qrSvg}
          interactive
          bind:editingField
          {visibility}
          {layout}
          {layoutEditMode}
          onDataChange={(next) => {
            data = next;
          }}
          onCoverTap={() => {
            layoutEditMode = !layoutEditMode;
            if (layoutEditMode) editingField = null;
          }}
          onLayoutChange={(next) => {
            layout = next;
          }}
          onQrClick={onOpenQr ? () => onOpenQr(data.url) : undefined}
        />
      </div>

      {#if editingField}
        <div class="glass-strong flex shrink-0 items-center gap-2 rounded-full py-1 pr-1.5 pl-3 shadow-lg">
          <span class="text-[11.5px] font-semibold" style="color: var(--text-muted);">
            {editingFieldLabel}
          </span>
          <button
            type="button"
            use:pressable
            onpointerdown={(e) => e.preventDefault()}
            onclick={finishInlineEdit}
            class="btn-primary press-spring h-7 rounded-full px-3 text-[11.5px] font-semibold"
          >
            {t.flexCardDone}
          </button>
        </div>
      {:else}
        <p class="shrink-0 rounded-full bg-black/55 px-3 py-1 text-center text-[11px] font-medium text-white/95 shadow-sm">
          {layoutEditMode ? t.flexCardEditHint : t.flexCardTapHint}
        </p>
      {/if}

      <div class="flex w-full shrink-0 flex-col items-center gap-2.5">
        <div
          bind:this={settingsWrapEl}
          inert={!layoutEditMode}
          class="flexcard-settings-dock w-full"
          class:is-open={layoutEditMode}
        >
          <div class="flexcard-settings-clip">
            <div
              bind:this={settingsInnerEl}
              class="flexcard-settings-inner flex w-full flex-col gap-2.5 rounded-[18px] border px-3.5 py-3 shadow-2xl"
            >
              <div class="flex flex-wrap items-center justify-between gap-2">
                <button
                  type="button"
                  use:pressable
                  onclick={() => {
                    layout = {
                      ...layout,
                      coverSide: layout.coverSide === "left" ? "right" : "left",
                    };
                  }}
                  class="btn-secondary press-spring h-8 rounded-[10px] px-2.5 text-[11.5px]"
                >
                  {layout.coverSide === "left" ? t.flexCardCoverRight : t.flexCardCoverLeft}
                </button>
                <div class="flex items-center gap-1.5">
                  <button
                    type="button"
                    use:pressable
                    onclick={() => {
                      layout = createDefaultFlexCardLayout();
                      visibility = createDefaultFlexCardVisibility();
                    }}
                    class="btn-secondary press-spring h-8 rounded-[10px] px-2.5 text-[11.5px]"
                  >
                    {t.flexCardResetLayout}
                  </button>
                  <button
                    type="button"
                    use:pressable
                    onclick={() => {
                      layoutEditMode = false;
                    }}
                    class="btn-primary press-spring h-8 rounded-[10px] px-3 text-[11.5px]"
                  >
                    {t.flexCardDone}
                  </button>
                </div>
              </div>
              <div class="flex flex-wrap gap-1.5">
                {#each visibilityItems as item (item.key)}
                  <button
                    type="button"
                    use:pressable
                    aria-pressed={visibility[item.key]}
                    onclick={() => (visibility[item.key] = !visibility[item.key])}
                    class="press-spring h-7 rounded-full px-2.5 text-[11px] font-semibold transition-opacity"
                    style={visibility[item.key]
                      ? "background: var(--primary-fill); color: var(--primary-fg);"
                      : "background: var(--surface-subtle); color: var(--text-muted); opacity: 0.7; text-decoration: line-through;"}
                  >
                    {item.label}
                  </button>
                {/each}
              </div>
              <div class="flex items-center gap-2.5">
                <span class="shrink-0 text-[11.5px] font-semibold" style="color: var(--text-muted);">
                  {t.flexCardZoom}
                </span>
                <RangeSlider
                  min={1}
                  max={2}
                  step={0.05}
                  value={layout.coverScale}
                  ariaLabel={t.flexCardZoom}
                  instantTouch
                  onInput={(v) => {
                    layout = { ...layout, coverScale: v };
                  }}
                  class="min-w-0 flex-1"
                />
                <span class="w-10 text-right text-[11.5px] font-semibold tabular-nums" style="color: var(--text-muted);">
                  {layout.coverScale.toFixed(2)}x
                </span>
              </div>
            </div>
          </div>
        </div>

        <div class="glass-strong flex touch-none items-center gap-1.5 rounded-full px-2.5 py-1.5">
        <button
          bind:this={settingsTriggerEl}
          type="button"
          use:pressable
          aria-pressed={layoutEditMode}
          onclick={() => {
            layoutEditMode = !layoutEditMode;
            if (layoutEditMode) editingField = null;
          }}
          aria-label={t.flexCardCustomizeBtn}
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style={layoutEditMode
            ? "background: var(--primary-fill); color: var(--primary-fg);"
            : "color: var(--text);"}
        >
          <SlidersHorizontal size={17} />
        </button>

        <button
          type="button"
          use:pressable
          onclick={() => (mode = mode === "dark" ? "light" : "dark")}
          aria-label={mode === "dark" ? t.flexCardLightBg : t.flexCardDarkBg}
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
          {#if saving}
            <Loader2 size={17} class="animate-spin" />
          {:else}
            <Download size={17} />
          {/if}
        </button>

        <button
          type="button"
          use:pressable
          onclick={() => void handleShareLink()}
          aria-label={t.copyLinkBtn}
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
    </div>
  </div>
{/if}

<style>
  .flexcard-modal-dialog {
    overflow-x: hidden;
    overflow-y: auto;
    overscroll-behavior: none;
    scrollbar-width: none;
  }

  .flexcard-modal-dialog::-webkit-scrollbar {
    display: none;
  }

  .flexcard-settings-dock {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 260ms var(--ease-out);
    visibility: hidden;
    pointer-events: none;
  }

  .flexcard-settings-dock.is-open {
    grid-template-rows: 1fr;
  }

  .flexcard-settings-clip {
    min-height: 0;
    overflow: hidden;
  }

  .flexcard-settings-inner {
    background-color: color-mix(in srgb, var(--surface-elevated) 95%, transparent);
    border-color: var(--border);
    transform-origin: center top;
    will-change: transform, opacity;
    contain: layout style paint;
    touch-action: pan-y;
    overscroll-behavior: none;
  }
</style>
