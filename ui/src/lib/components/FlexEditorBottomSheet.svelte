<script lang="ts">
  import { Check, MessageSquare, Palette, Tag, Trash2, Upload, User, X } from "lucide-svelte";
  import { onDestroy, onMount, tick } from "svelte";
  import {
    FLEX_CARD_ASPECT_RATIOS,
    FLEX_CARD_COLOR_PALETTE,
    FLEX_COMMENT_MAX_CHARS,
    FLEX_REVIEWER_NAME_MAX_CHARS,
    FLEX_STATIC_PRESETS,
    computeFlexInfoInkTheme,
    normalizeHexColor,
    splitGraphemes,
    type FlexCardAspectRatio,
    type FlexCardDictionary,
    type FlexCardInfoBgMode,
    type FlexCardStaticPreset,
  } from "../flexCard";
  import { prefersReducedMotion, pressable } from "../motion";
  import ToggleSwitch from "./ToggleSwitch.svelte";

  export type FlexEditorSheetKind = "color" | "comment" | "tags";

  let {
    activeSheet = null,
    infoBgMode,
    infoBgColor,
    aspectRatio,
    shadowEnabled,
    staticPreset,
    personalNote,
    reviewerName,
    showReviewerName,
    avatarDataUrl = null,
    availableTags = [],
    selectedTags = [],
    ft,
    onChangeInfoBgMode,
    onChangeInfoBgColor,
    onChangeAspectRatio,
    onChangeShadowEnabled,
    onChangeStaticPreset,
    onUpdatePersonalNote,
    onUpdateReviewerName,
    onToggleShowReviewerName,
    onPickAvatar,
    onClearAvatar,
    onToggleTag,
    onDismiss,
    onMetricsChange,
  }: {
    activeSheet: FlexEditorSheetKind | null;
    infoBgMode: FlexCardInfoBgMode;
    infoBgColor: string;
    aspectRatio: FlexCardAspectRatio;
    shadowEnabled: boolean;
    staticPreset: FlexCardStaticPreset;
    personalNote: string;
    reviewerName: string;
    showReviewerName: boolean;
    avatarDataUrl?: string | null;
    availableTags: string[];
    selectedTags: string[];
    ft: FlexCardDictionary;
    onChangeInfoBgMode: (mode: FlexCardInfoBgMode) => void;
    onChangeInfoBgColor: (hex: string) => void;
    onChangeAspectRatio: (ratio: FlexCardAspectRatio) => void;
    onChangeShadowEnabled: (enabled: boolean) => void;
    onChangeStaticPreset: (preset: FlexCardStaticPreset) => void;
    onUpdatePersonalNote: (value: string) => void;
    onUpdateReviewerName: (value: string) => void;
    onToggleShowReviewerName: (next: boolean) => void;
    onPickAvatar: (file: File) => void;
    onClearAvatar: () => void;
    onToggleTag: (tag: string) => void;
    onDismiss: () => void;
    onMetricsChange?: (metrics: { heightPx: number; keyboardInsetPx: number }) => void;
  } = $props();

  let sheetEl = $state<HTMLDivElement | null>(null);
  let commentInputEl = $state<HTMLTextAreaElement | null>(null);
  let avatarFileInputEl = $state<HTMLInputElement | null>(null);

  let keyboardInsetPx = $state(0);
  let dragOffsetY = $state(0);
  let isDragging = $state(false);
  let dragPointerId: number | null = null;
  let dragStartY = 0;
  let dragStartTime = 0;
  let reducedMotion = $state(prefersReducedMotion());
  let renderedSheet = $state<FlexEditorSheetKind | null>(null);
  let sheetVisible = $state(false);
  let unmountTimer: number | null = null;
  let enterRafId: number | null = null;

  const personalNoteCharCount = $derived(splitGraphemes(personalNote).length);
  const reviewerNameCharCount = $derived(splitGraphemes(reviewerName).length);

  function clearSheetTimers() {
    if (unmountTimer !== null) {
      window.clearTimeout(unmountTimer);
      unmountTimer = null;
    }
    if (enterRafId !== null) {
      cancelAnimationFrame(enterRafId);
      enterRafId = null;
    }
  }

  function reportMetrics() {
    if (!onMetricsChange) return;
    if (!activeSheet || !sheetVisible) {
      onMetricsChange({ heightPx: 0, keyboardInsetPx: 0 });
      return;
    }
    const h = sheetEl?.offsetHeight ?? 0;
    onMetricsChange({ heightPx: h, keyboardInsetPx });
  }

  function updateKeyboardInset() {
    if (typeof window === "undefined") return;
    const vv = window.visualViewport;
    if (!vv) {
      keyboardInsetPx = 0;
      reportMetrics();
      return;
    }
    const inset = Math.max(0, Math.round(window.innerHeight - (vv.height + vv.offsetTop)));
    keyboardInsetPx = inset > 40 ? inset : 0;
    reportMetrics();
  }

  $effect(() => {
    const current = activeSheet;
    clearSheetTimers();
    if (!current) {
      sheetVisible = false;
      dragOffsetY = 0;
      isDragging = false;
      keyboardInsetPx = 0;
      onMetricsChange?.({ heightPx: 0, keyboardInsetPx: 0 });
      if (reducedMotion) {
        renderedSheet = null;
      } else {
        unmountTimer = window.setTimeout(() => {
          unmountTimer = null;
          renderedSheet = null;
        }, 220);
      }
      return;
    }

    const wasClosed = renderedSheet === null;
    renderedSheet = current;
    if (wasClosed && !reducedMotion) {
      sheetVisible = false;
      enterRafId = requestAnimationFrame(() => {
        enterRafId = null;
        sheetVisible = true;
      });
    } else {
      sheetVisible = true;
    }

    void tick().then(() => {
      updateKeyboardInset();
      reportMetrics();
      if (current === "comment" && commentInputEl) {
        try {
          commentInputEl.focus({ preventScroll: true });
        } catch {
          commentInputEl.focus();
        }
      }
    });
  });

  $effect(() => {
    const el = sheetEl;
    const visible = renderedSheet !== null && sheetVisible;
    if (!el || !visible || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => {
      reportMetrics();
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  function onHandlePointerDown(e: PointerEvent) {
    const target = e.target as HTMLElement | null;
    if (target?.closest("button, input, textarea, select, label")) return;
    dragPointerId = e.pointerId;
    dragStartY = e.clientY;
    dragStartTime = performance.now();
    dragOffsetY = 0;
    isDragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onHandlePointerMove(e: PointerEvent) {
    if (dragPointerId !== e.pointerId) return;
    const dy = e.clientY - dragStartY;
    dragOffsetY = dy < 0 ? Math.max(-18, dy * 0.2) : dy;
  }

  function onHandlePointerUp(e: PointerEvent) {
    if (dragPointerId !== e.pointerId) return;
    try {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // Ignore already released.
    }
    const dy = dragOffsetY;
    const elapsed = Math.max(16, performance.now() - dragStartTime);
    const velocity = (dy / elapsed) * 1000;
    dragPointerId = null;
    isDragging = false;
    dragOffsetY = 0;

    if (dy > 64 || (dy > 24 && velocity > 420)) {
      onDismiss();
    }
  }

  onMount(() => {
    reducedMotion = prefersReducedMotion();
    const vv = typeof window !== "undefined" ? window.visualViewport : null;
    const onVvChange = () => updateKeyboardInset();
    if (vv) {
      vv.addEventListener("resize", onVvChange, { passive: true });
      vv.addEventListener("scroll", onVvChange, { passive: true });
    }
    window.addEventListener("resize", onVvChange, { passive: true });
    return () => {
      if (vv) {
        vv.removeEventListener("resize", onVvChange);
        vv.removeEventListener("scroll", onVvChange);
      }
      window.removeEventListener("resize", onVvChange);
    };
  });

  onDestroy(() => {
    clearSheetTimers();
    onMetricsChange?.({ heightPx: 0, keyboardInsetPx: 0 });
  });

  const sheetTitle = $derived(
    renderedSheet === "color"
      ? ft.flexCardInfoBgLabel
      : renderedSheet === "comment"
        ? ft.flexCardPersonalNoteLabel
        : ft.flexCardTagsLabel
  );
</script>

{#if renderedSheet !== null}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={sheetEl}
    data-flex-editor-sheet={renderedSheet}
    onclick={(e) => e.stopPropagation()}
    class="fixed inset-x-0 bottom-0 z-[50] mx-auto flex max-h-[42dvh] w-full max-w-xl flex-col overflow-hidden rounded-t-[26px]"
    style="
      background: linear-gradient(180deg, rgba(24, 28, 42, 0.78), rgba(13, 16, 24, 0.90));
      backdrop-filter: blur(28px) saturate(1.45) brightness(1.08);
      -webkit-backdrop-filter: blur(28px) saturate(1.45) brightness(1.08);
      border-top: 1px solid rgba(255, 255, 255, 0.24);
      box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.30), 0 -14px 36px rgba(0, 0, 0, 0.45);
      color: #f8fafc;
      transform: {sheetVisible ? `translate3d(0px, ${(dragOffsetY - keyboardInsetPx).toFixed(1)}px, 0)` : 'translate3d(0px, 100%, 0)'};
      transition: {isDragging || reducedMotion ? 'none' : 'transform 220ms cubic-bezier(0.22, 1, 0.36, 1)'};
      padding-bottom: max(0.75rem, var(--safe-bottom));
    "
  >
    <!-- Grabber + Header (Swipe Down to Dismiss) -->
    <div
      data-flex-sheet-handle
      onpointerdown={onHandlePointerDown}
      onpointermove={onHandlePointerMove}
      onpointerup={onHandlePointerUp}
      onpointercancel={onHandlePointerUp}
      class="flex shrink-0 flex-col select-none"
      style="touch-action: none;"
    >
      <div class="flex justify-center pt-2 pb-1" aria-hidden="true">
        <span class="h-1 w-10 rounded-full bg-white/30"></span>
      </div>
      <div class="flex items-center justify-between gap-2 px-4 pb-2.5">
        <div class="flex items-center gap-2 text-xs font-bold tracking-tight text-white/95">
          {#if renderedSheet === "color"}
            <Palette size={14} style="color: var(--accent);" />
          {:else if renderedSheet === "comment"}
            <MessageSquare size={14} style="color: var(--accent);" />
          {:else}
            <Tag size={14} style="color: var(--accent);" />
          {/if}
          <span>{sheetTitle}</span>
        </div>
        <button
          type="button"
          use:pressable
          onclick={onDismiss}
          aria-label={ft.flexCardClose}
          class="inline-flex h-7 w-7 items-center justify-center rounded-full border border-white/15 bg-white/10 text-white/80"
        >
          <X size={14} />
        </button>
      </div>
    </div>

    <!-- Sheet Body -->
    <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto overscroll-contain px-4 pb-3">
      {#if renderedSheet === "color"}
        <div class="grid grid-cols-2 gap-1.5 rounded-xl border border-white/12 bg-black/25 p-1">
          <button
            type="button"
            use:pressable
            aria-pressed={infoBgMode === "blur"}
            onclick={() => onChangeInfoBgMode("blur")}
            class="min-h-[32px] rounded-lg px-2.5 text-xs font-semibold transition-colors"
            style="
              background-color: {infoBgMode === 'blur' ? 'var(--accent)' : 'transparent'};
              color: {infoBgMode === 'blur' ? 'var(--accent-fg, #fff)' : 'rgba(248,250,252,0.85)'};
            "
          >
            {ft.flexCardInfoBgBlur}
          </button>
          <button
            type="button"
            use:pressable
            aria-pressed={infoBgMode === "color"}
            onclick={() => onChangeInfoBgMode("color")}
            class="min-h-[32px] rounded-lg px-2.5 text-xs font-semibold transition-colors"
            style="
              background-color: {infoBgMode === 'color' ? 'var(--accent)' : 'transparent'};
              color: {infoBgMode === 'color' ? 'var(--accent-fg, #fff)' : 'rgba(248,250,252,0.85)'};
            "
          >
            {ft.flexCardInfoBgColor}
          </button>
        </div>

        {#if infoBgMode === "color"}
          <div class="flex flex-wrap items-center gap-2">
            {#each FLEX_CARD_COLOR_PALETTE as swatch (swatch)}
              {@const isActive = infoBgColor.toLowerCase() === swatch.toLowerCase()}
              {@const swatchInk = computeFlexInfoInkTheme("color", swatch)}
              <button
                type="button"
                use:pressable
                onclick={() => onChangeInfoBgColor(swatch)}
                aria-label={swatch}
                aria-pressed={isActive}
                class="relative flex h-7 w-7 items-center justify-center rounded-full border-2"
                style="
                  background-color: {swatch};
                  border-color: {isActive ? 'var(--accent)' : 'rgba(255,255,255,0.28)'};
                "
              >
                {#if isActive}
                  <Check size={12} style="color: {swatchInk.textPrimary};" />
                {/if}
              </button>
            {/each}

            <label
              title={ft.flexCardCustomColorLabel}
              class="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-white/20 bg-white/10 px-2.5 text-[11px] font-semibold text-white"
            >
              <span
                class="h-3.5 w-3.5 rounded-full border border-white/30"
                style="background-color: {infoBgColor};"
              ></span>
              <span class="font-mono text-[10px] uppercase">{infoBgColor}</span>
              <input
                type="color"
                aria-label={ft.flexCardCustomColorLabel}
                value={infoBgColor}
                oninput={(e) => onChangeInfoBgColor(normalizeHexColor((e.currentTarget as HTMLInputElement).value))}
                class="sr-only"
              />
            </label>
          </div>
        {/if}

        <div class="flex flex-col gap-1.5 border-t border-white/10 pt-2.5">
          <span class="text-[10px] font-semibold uppercase tracking-wide text-white/60">
            {ft.flexCardAspectRatioLabel}
          </span>
          <div class="grid grid-cols-7 gap-1">
            {#each FLEX_CARD_ASPECT_RATIOS as ratio (ratio)}
              <button
                type="button"
                use:pressable
                aria-pressed={aspectRatio === ratio}
                onclick={() => onChangeAspectRatio(ratio)}
                class="min-h-[28px] rounded-lg border px-1 text-[11px] font-semibold"
                style="
                  border-color: {aspectRatio === ratio ? 'var(--accent)' : 'rgba(255,255,255,0.14)'};
                  background-color: {aspectRatio === ratio ? 'var(--accent)' : 'rgba(255,255,255,0.06)'};
                  color: #f8fafc;
                "
              >
                {ratio}
              </button>
            {/each}
          </div>
        </div>

        <div class="flex items-center justify-between gap-3 border-t border-white/10 pt-2.5">
          <span class="text-xs font-medium text-white/90">{ft.flexCardDropShadowToggle}</span>
          <ToggleSwitch
            checked={shadowEnabled}
            ariaLabel={ft.flexCardDropShadowToggle}
            size="sm"
            onchange={onChangeShadowEnabled}
          />
        </div>

        <div class="flex items-center justify-between gap-2 border-t border-white/10 pt-2.5">
          <span class="text-[11px] font-medium text-white/75">{ft.flexCardResolutionLabel}</span>
          <div class="flex items-center gap-1">
            {#each FLEX_STATIC_PRESETS as preset (preset)}
              <button
                type="button"
                use:pressable
                onclick={() => onChangeStaticPreset(preset)}
                class="min-h-[26px] rounded-md border px-2 text-[11px] font-semibold"
                style="
                  border-color: {staticPreset === preset ? 'var(--accent)' : 'rgba(255,255,255,0.14)'};
                  background-color: {staticPreset === preset ? 'var(--accent)' : 'rgba(255,255,255,0.06)'};
                  color: #f8fafc;
                "
              >
                {preset}
              </button>
            {/each}
          </div>
        </div>
      {:else if renderedSheet === "comment"}
        <div class="flex items-center justify-between gap-2">
          <span class="text-[11px] font-medium text-white/70">{ft.flexCardPersonalNoteLabel}</span>
          <span class="font-mono text-[11px] font-semibold text-white/60">
            {personalNoteCharCount}/{FLEX_COMMENT_MAX_CHARS}
          </span>
        </div>
        <textarea
          bind:this={commentInputEl}
          rows="2"
          maxlength={FLEX_COMMENT_MAX_CHARS}
          value={personalNote}
          oninput={(e) => {
            const target = e.currentTarget as HTMLTextAreaElement;
            onUpdatePersonalNote(target.value);
          }}
          placeholder={ft.flexCardPersonalNotePlaceholder}
          class="w-full resize-none rounded-xl border border-white/15 bg-black/30 px-3 py-2 text-xs leading-relaxed text-white outline-none placeholder:text-white/40"
        ></textarea>

        <div class="flex items-center justify-between gap-3 pt-0.5">
          <span class="text-xs font-medium text-white/90">{ft.flexCardReviewerNameToggle}</span>
          <ToggleSwitch
            checked={showReviewerName}
            ariaLabel={ft.flexCardReviewerNameToggle}
            size="sm"
            onchange={onToggleShowReviewerName}
          />
        </div>

        {#if showReviewerName}
          <div class="flex items-center gap-2">
            <input
              type="text"
              maxlength={FLEX_REVIEWER_NAME_MAX_CHARS}
              value={reviewerName}
              oninput={(e) => onUpdateReviewerName((e.currentTarget as HTMLInputElement).value)}
              placeholder={ft.flexCardReviewerNamePlaceholder}
              class="min-w-0 flex-1 rounded-xl border border-white/15 bg-black/30 px-3 py-1.5 text-xs font-bold text-white outline-none placeholder:text-white/40"
            />
            <span class="shrink-0 font-mono text-[11px] text-white/60">
              {reviewerNameCharCount}/{FLEX_REVIEWER_NAME_MAX_CHARS}
            </span>
          </div>
        {/if}

        <div class="flex items-center justify-between gap-2 border-t border-white/10 pt-2">
          <div class="flex items-center gap-2">
            <div class="flex h-7 w-7 shrink-0 items-center justify-center overflow-hidden rounded-full border border-white/25 bg-white/10">
              {#if avatarDataUrl}
                <img src={avatarDataUrl} alt="" class="h-full w-full object-cover" />
              {:else}
                <User size={13} class="text-white/70" />
              {/if}
            </div>
            <span class="text-xs font-medium text-white/90">{ft.flexCardAvatarLabel}</span>
          </div>
          <div class="flex items-center gap-1.5">
            <input
              bind:this={avatarFileInputEl}
              type="file"
              accept="image/*"
              class="hidden"
              onchange={(e) => {
                const input = e.currentTarget as HTMLInputElement;
                const file = input.files?.[0];
                input.value = "";
                if (file) onPickAvatar(file);
              }}
            />
            <button
              type="button"
              use:pressable
              onclick={() => avatarFileInputEl?.click()}
              class="inline-flex min-h-[28px] items-center gap-1 rounded-lg border border-white/20 bg-white/10 px-2.5 text-[11px] font-semibold text-white"
            >
              <Upload size={11} />
              <span>{ft.flexCardAvatarUploadBtn}</span>
            </button>
            {#if avatarDataUrl}
              <button
                type="button"
                use:pressable
                onclick={onClearAvatar}
                class="inline-flex min-h-[28px] items-center gap-1 rounded-lg border border-white/15 bg-white/5 px-2 text-[11px] font-medium text-white/80"
              >
                <Trash2 size={11} />
                <span>{ft.flexCardAvatarClearBtn}</span>
              </button>
            {/if}
          </div>
        </div>
      {:else}
        <div class="flex items-center justify-between text-[11px] text-white/70">
          <span>{ft.flexCardTagsLabel}</span>
          <span class="font-mono">{selectedTags.length}/{Math.min(availableTags.length, 18)}</span>
        </div>
        {#if availableTags.length > 0}
          <div class="flex flex-wrap gap-1.5">
            {#each availableTags.slice(0, 18) as tag (tag)}
              {@const active = selectedTags.includes(tag)}
              <button
                type="button"
                use:pressable
                aria-pressed={active}
                onclick={() => onToggleTag(tag)}
                class="rounded-full border px-2.5 py-1 text-[11px] font-semibold transition-colors"
                style="
                  border-color: {active ? 'var(--accent)' : 'rgba(255,255,255,0.16)'};
                  background-color: {active ? 'var(--accent-soft)' : 'rgba(255,255,255,0.06)'};
                  color: {active ? 'var(--accent)' : 'rgba(248,250,252,0.8)'};
                "
              >
                {tag}
              </button>
            {/each}
          </div>
        {:else}
          <p class="text-xs text-white/60">{ft.flexCardAddTagsHint}</p>
        {/if}
      {/if}
    </div>
  </div>
{/if}
