<script lang="ts">
  import {
    AlertCircle,
    Download,
    ExternalLink,
    Eye,
    EyeOff,
    Globe,
    Languages,
    Loader2,
    Pause,
    Play,
    RefreshCw,
    RotateCw,
    ScanSearch,
    Sparkles,
    Square,
    X,
  } from "lucide-svelte";
  import { LANGUAGE_OPTIONS } from "../i18n";
  import { popoverPop } from "../motion";
  import { aiTranslateStore } from "../stores/aiTranslate.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import type { Language, OneHandedMode, TranslationEngine } from "../types";
  import SquishSwitch from "./SquishSwitch.svelte";

  let {
    oneHandedMode = "default",
    activePageToken = "",
    seriesId = 0,
    chapterId = "",
    pageIndex = 0,
    open = $bindable(false),
    onOpenAccessibilitySettings,
    onRetranslateCurrentPage,
  }: {
    oneHandedMode?: OneHandedMode;
    activePageToken?: string;
    seriesId?: number;
    chapterId?: string;
    pageIndex?: number;
    open?: boolean;
    onOpenAccessibilitySettings?: () => void;
    onRetranslateCurrentPage?: () => void;
  } = $props();

  const MAX_CONTEXT_CHARS = 3000;

  function portal(node: HTMLElement) {
    if (typeof document !== "undefined") {
      document.body.appendChild(node);
    }
    return {
      destroy() {
        node.remove();
      },
    };
  }

  const t = $derived(settingsStore.t);
  const a11y = $derived(settingsStore.value.accessibility);
  const bubbleOn = $derived(a11y.bubbleAutoZoom);
  const translateOn = $derived(a11y.aiTranslationOverlay);
  const newCharPromptOn = $derived(a11y.newCharacterPromptEnabled ?? true);
  const anyActive = $derived(bubbleOn || translateOn);
  const peekOriginal = $derived(aiTranslateStore.peekOriginal);
  const activeEngine = $derived(aiTranslateStore.activeEngine);
  const ocrReady = $derived(aiTranslateStore.ocrReady);
  const translationPaused = $derived(aiTranslateStore.translationPaused);
  const tier2Supported = $derived(aiTranslateStore.tier2Supported);
  const tier2Ready = $derived(aiTranslateStore.tier2Ready);
  const tier2Model = $derived(aiTranslateStore.tier2Model);
  const downloading = $derived(aiTranslateStore.downloading);
  const downloadPaused = $derived(aiTranslateStore.downloadPaused);
  const tier2PartialBytes = $derived(aiTranslateStore.tier2PartialBytes);
  const progress = $derived(aiTranslateStore.downloadProgress);
  const busyWorking = $derived(aiTranslateStore.isTranslating);
  const pageError = $derived(anyActive ? aiTranslateStore.getPageError(activePageToken) : null);

  let contextDraft = $state("");
  let contextDirty = $state(false);
  let lastSyncedSeriesId = -1;
  let savingContext = $state(false);
  let rescanning = $state(false);
  let retranslatingGg = $state(false);

  $effect(() => {
    const sid = seriesId;
    const serverCtx = aiTranslateStore.seriesContext?.mainContext ?? "";
    if (sid !== lastSyncedSeriesId) {
      lastSyncedSeriesId = sid;
      contextDirty = false;
      contextDraft = serverCtx.slice(0, MAX_CONTEXT_CHARS);
      return;
    }
    if (!contextDirty) {
      contextDraft = serverCtx.slice(0, MAX_CONTEXT_CHARS);
    }
  });

  const pillLabel = $derived(
    activeEngine === "ai_local" ? t.aiPillLocalBadge : t.aiPillGgBadge
  );

  const compactPillLabel = $derived(
    activeEngine === "ai_local" ? "AI" : t.aiPillCompactQuick
  );

  const translateToggleLabel = $derived(
    activeEngine === "ai_local"
      ? t.a11yLocalAiTranslateToggleTitle
      : t.a11yGgTranslateToggleTitle
  );

  const pausedPercent = $derived.by(() => {
    const req = tier2Model?.requiredBytes ?? 1_455_437_792;
    if (req <= 0 || tier2PartialBytes <= 0) return 0;
    return Math.min(99, Math.round((tier2PartialBytes / req) * 100));
  });

  function stopEvt(e: Event) {
    e.stopPropagation();
  }

  function togglePopover(e: MouseEvent) {
    e.stopPropagation();
    open = !open;
    if (open) {
      void aiTranslateStore.init();
      if (seriesId > 0 && activeEngine === "ai_local") {
        void aiTranslateStore.loadSeriesContext(seriesId);
      }
    }
  }

  async function handleEngineSelect(engine: TranslationEngine) {
    if (engine === activeEngine) return;
    await aiTranslateStore.setEngine(engine);
    if (engine === "ai_local" && seriesId > 0) {
      void aiTranslateStore.loadSeriesContext(seriesId);
    }
  }

  async function handleRescanContext() {
    if (seriesId <= 0 || rescanning) return;
    rescanning = true;
    try {
      contextDirty = false;
      await aiTranslateStore.rescanSeriesContext(seriesId);
    } finally {
      rescanning = false;
    }
  }

  async function handleSaveAndRetranslate() {
    if (savingContext) return;
    savingContext = true;
    try {
      if (seriesId > 0) {
        await aiTranslateStore.saveSeriesContext(
          seriesId,
          contextDraft.slice(0, MAX_CONTEXT_CHARS),
          true
        );
        contextDirty = false;
      }
      if (activePageToken) {
        await aiTranslateStore.retranslatePage(activePageToken, {
          seriesId,
          chapterId,
          pageIndex,
          engineOverride: "ai_local",
        });
      }
      onRetranslateCurrentPage?.();
    } finally {
      savingContext = false;
    }
  }

  async function handleRetranslateGg() {
    if (retranslatingGg || !activePageToken) return;
    retranslatingGg = true;
    try {
      await aiTranslateStore.retranslatePage(activePageToken, {
        seriesId,
        chapterId,
        pageIndex,
        engineOverride: "gg_translate",
      });
      onRetranslateCurrentPage?.();
    } finally {
      retranslatingGg = false;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="relative flex items-center"
  onpointerdown={stopEvt}
  ontouchstart={stopEvt}
  onclick={stopEvt}
  onwheel={stopEvt}
>
  <button
    type="button"
    onclick={togglePopover}
    aria-expanded={open}
    aria-label={t.a11yAiToolsTitle}
    class="gpu-press relative flex min-h-[34px] items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-semibold transition-colors"
    style="border-color: {pageError
      ? 'var(--danger)'
      : anyActive || open
        ? 'var(--accent)'
        : 'var(--border-strong)'}; background: {anyActive || open
      ? 'color-mix(in srgb, var(--accent) 16%, var(--surface))'
      : 'var(--surface-subtle)'}; color: {pageError
      ? 'var(--danger)'
      : anyActive || open
        ? 'var(--accent)'
        : 'var(--text)'};"
  >
    {#if busyWorking || downloading || rescanning || savingContext || retranslatingGg}
      <Loader2 size={12} class="animate-spin" style="color: var(--accent);" />
    {:else if pageError}
      <AlertCircle size={12} style="color: var(--danger);" />
    {:else}
      <Sparkles size={12} style="color: {anyActive ? 'var(--accent)' : 'currentColor'};" />
    {/if}
    <span class="hidden sm:inline">{pillLabel}</span>
    <span class="sm:hidden">{compactPillLabel}</span>
  </button>

  {#if open}
    <!-- Portal to document.body so header transform never clips popover on 360-412px mobile viewports -->
    <div
      use:portal
      onpointerdown={stopEvt}
      ontouchstart={stopEvt}
      onclick={stopEvt}
      onwheel={stopEvt}
    >
      <!-- Backdrop -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        onclick={() => (open = false)}
        class="fixed inset-0 z-40 bg-black/35 sm:bg-transparent"
      ></div>

      <div
        transition:popoverPop|local={{ duration: 150, y: -6 }}
        role="dialog"
        aria-label={t.a11yAiToolsTitle}
        class="popover-surface fixed inset-x-3 top-[calc(var(--safe-top)+3.75rem)] z-50 mx-auto flex max-h-[min(78dvh,34rem)] w-auto max-w-[21rem] flex-col gap-2.5 overflow-y-auto overscroll-contain rounded-2xl p-3.5 text-xs sm:mx-0 sm:w-[19.5rem] {oneHandedMode === 'right'
          ? 'sm:right-auto sm:left-4'
          : 'sm:left-auto sm:right-4'}"
        style="color: var(--text);"
      >
        <div class="flex items-center justify-between gap-2">
          <div class="flex min-w-0 items-center gap-1.5 text-[13px] font-semibold" style="color: var(--text);">
            <Sparkles size={14} class="shrink-0" style="color: var(--accent);" />
            <span class="truncate">{t.a11yAiToolsTitle}</span>
          </div>
          <div class="flex shrink-0 items-center gap-1">
            {#if onOpenAccessibilitySettings}
              <button
                type="button"
                onclick={() => {
                  open = false;
                  onOpenAccessibilitySettings();
                }}
                class="gpu-press flex h-8 w-8 items-center justify-center rounded-xl transition-colors"
                style="color: var(--accent); background: var(--surface-subtle);"
                title={t.settingsTabAccessibility}
                aria-label={t.settingsTabAccessibility}
              >
                <ExternalLink size={14} />
              </button>
            {/if}
            <button
              type="button"
              onclick={() => (open = false)}
              class="gpu-press flex h-8 w-8 items-center justify-center rounded-xl transition-colors"
              style="color: var(--text-muted); background: var(--surface-subtle);"
              aria-label={t.cancel}
            >
              <X size={14} />
            </button>
          </div>
        </div>

        <!-- Engine Selector: GG Translate vs AI Local -->
        <div class="grid grid-cols-2 gap-1.5" role="radiogroup" aria-label={t.a11yTranslationEngineTitle}>
          <button
            type="button"
            role="radio"
            aria-checked={activeEngine === "gg_translate"}
            onclick={() => void handleEngineSelect("gg_translate")}
            class="gpu-press flex min-h-[42px] items-center justify-center rounded-xl border px-2.5 py-2 text-center font-semibold transition-colors"
            style="border-color: {activeEngine === 'gg_translate' ? 'var(--accent)' : 'var(--border)'}; background: {activeEngine === 'gg_translate'
              ? 'color-mix(in srgb, var(--accent) 14%, var(--surface))'
              : 'var(--surface-subtle)'}; color: {activeEngine === 'gg_translate' ? 'var(--accent)' : 'var(--text)'};"
          >
            <span class="truncate">{t.aiEngineGgLabel}</span>
          </button>

          <button
            type="button"
            role="radio"
            aria-checked={activeEngine === "ai_local"}
            disabled={!tier2Supported}
            onclick={() => void handleEngineSelect("ai_local")}
            class="gpu-press flex min-h-[42px] items-center justify-center gap-1 rounded-xl border px-2.5 py-2 text-center font-semibold transition-colors disabled:opacity-45"
            style="border-color: {activeEngine === 'ai_local' ? 'var(--accent)' : 'var(--border)'}; background: {activeEngine === 'ai_local'
              ? 'color-mix(in srgb, var(--accent) 14%, var(--surface))'
              : 'var(--surface-subtle)'}; color: {activeEngine === 'ai_local' ? 'var(--accent)' : 'var(--text)'};"
          >
            <span class="truncate">{t.aiEngineLocalLabel}</span>
            {#if !tier2Ready && tier2Supported}
              <Download size={11} class="shrink-0" style="color: var(--accent);" />
            {/if}
          </button>
        </div>

        <!-- Engine Status Strip -->
        <div
          class="flex flex-wrap items-center justify-between gap-1.5 rounded-xl border px-2.5 py-2 text-[10px]"
          style="border-color: var(--border); background: var(--surface-subtle); color: var(--text-muted);"
        >
          <span class="font-semibold" style="color: var(--text);">
            {ocrReady ? t.aiStatusOcrReady : t.aiStatusOcrMissing}
          </span>
          <div class="flex items-center gap-1.5">
            {#if tier2Ready}
              <span class="font-medium" style="color: #10b981;">{t.aiStatusLocalModelReady}</span>
            {:else if tier2Supported && !downloading && !downloadPaused}
              <button
                type="button"
                onclick={() => void aiTranslateStore.downloadTier2()}
                class="inline-flex items-center gap-1 font-semibold underline"
                style="color: var(--accent);"
              >
                <Download size={10} />
                <span>{t.a11yDownloadBtn}</span>
              </button>
            {:else if downloadPaused}
              <span class="font-semibold" style="color: var(--accent);">{t.a11yStatusPaused} ({pausedPercent}%)</span>
            {:else if downloading}
              <span class="font-semibold" style="color: var(--accent);">{t.a11yStatusDownloading}</span>
            {:else}
              <span>{t.aiStatusLocalModelMissing}</span>
            {/if}
          </div>
        </div>

        {#if downloading && progress}
          <div
            class="flex flex-col gap-2 rounded-xl border p-2.5 text-[10px]"
            style="border-color: var(--border); background: var(--surface-subtle); color: var(--text-muted);"
          >
            <div class="flex items-center justify-between tabular-nums">
              <span>{t.a11yStatusDownloading}</span>
              <span class="font-semibold" style="color: var(--accent);">{Math.round(progress.percent)}%</span>
            </div>
            <div class="h-1.5 w-full overflow-hidden rounded-full" style="background: var(--border);">
              <div
                class="h-full w-full origin-left rounded-full transition-transform duration-150 ease-out"
                style="transform: scaleX({Math.min(1, Math.max(0.03, progress.percent / 100))}); background: var(--accent);"
              ></div>
            </div>
            <div class="grid grid-cols-2 gap-1.5">
              <button
                type="button"
                onclick={() => void aiTranslateStore.pauseDownload()}
                class="gpu-press inline-flex min-h-[32px] items-center justify-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-semibold"
                style="border-color: var(--border); background: var(--surface); color: var(--text);"
              >
                <Pause size={11} />
                <span>{t.a11yPauseDownloadBtn}</span>
              </button>
              <button
                type="button"
                onclick={() => void aiTranslateStore.cancelDownload()}
                class="gpu-press inline-flex min-h-[32px] items-center justify-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-semibold"
                style="border-color: var(--border); background: var(--surface); color: var(--danger);"
              >
                <Square size={10} />
                <span>{t.a11yStopDownloadBtn}</span>
              </button>
            </div>
          </div>
        {:else if downloadPaused && tier2Supported && !tier2Ready}
          <div
            class="flex flex-col gap-2 rounded-xl border p-2.5 text-[10px]"
            style="border-color: var(--border); background: var(--surface-subtle); color: var(--text-muted);"
          >
            <div class="flex items-center justify-between tabular-nums">
              <span>{t.a11yStatusPaused}</span>
              <span class="font-semibold" style="color: var(--accent);">{pausedPercent}%</span>
            </div>
            <div class="h-1.5 w-full overflow-hidden rounded-full" style="background: var(--border);">
              <div
                class="h-full w-full origin-left rounded-full"
                style="transform: scaleX({Math.min(1, Math.max(0.03, pausedPercent / 100))}); background: var(--accent);"
              ></div>
            </div>
            <div class="grid grid-cols-2 gap-1.5">
              <button
                type="button"
                onclick={() => void aiTranslateStore.downloadTier2()}
                class="gpu-press inline-flex min-h-[32px] items-center justify-center gap-1 rounded-lg px-2 py-1 text-[11px] font-semibold"
                style="background: var(--accent); color: var(--accent-fg);"
              >
                <Play size={11} />
                <span>{t.a11yResumeDownloadBtn}</span>
              </button>
              <button
                type="button"
                onclick={() => void aiTranslateStore.cancelDownload()}
                class="gpu-press inline-flex min-h-[32px] items-center justify-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-semibold"
                style="border-color: var(--border); background: var(--surface); color: var(--danger);"
              >
                <Square size={10} />
                <span>{t.a11yStopDownloadBtn}</span>
              </button>
            </div>
          </div>
        {/if}

        {#if translationPaused}
          <button
            type="button"
            onclick={() => aiTranslateStore.resumeTranslation()}
            class="gpu-press flex min-h-[36px] items-center justify-center gap-1.5 rounded-xl border px-3 py-1.5 text-[11px] font-semibold"
            style="border-color: var(--accent); background: color-mix(in srgb, var(--accent) 14%, var(--surface)); color: var(--accent);"
          >
            <RotateCw size={12} />
            <span>{t.aiResumeTranslation}</span>
          </button>
        {/if}

        <!-- Quick Toggles: Translation Overlay, Bubble Auto-Zoom, Peek Original, Target Language -->
        <div
          class="flex flex-col gap-2 rounded-xl border p-2.5"
          style="border-color: var(--border); background: var(--surface-subtle);"
        >
          <div class="flex items-center justify-between gap-2">
            <span class="flex min-w-0 items-center gap-1.5 font-medium" style="color: var(--text);">
              <Languages size={13} class="shrink-0" style="color: var(--accent);" />
              <span class="truncate">{translateToggleLabel}</span>
            </span>
            <SquishSwitch
              checked={translateOn}
              onchange={(checked) => void aiTranslateStore.requestToggleTranslation(checked)}
            />
          </div>

          <div class="flex items-center justify-between gap-2">
            <span class="flex min-w-0 items-center gap-1.5 font-medium" style="color: var(--text);">
              <ScanSearch size={13} class="shrink-0" style="color: var(--accent);" />
              <span class="truncate">{t.a11yBubbleZoomTitle}</span>
            </span>
            <SquishSwitch
              checked={bubbleOn}
              onchange={(checked) => void aiTranslateStore.requestToggleBubbleZoom(checked)}
            />
          </div>

          {#if translateOn}
            <div class="flex items-center justify-between gap-2 border-t pt-2" style="border-color: var(--border);">
              <button
                type="button"
                onclick={() => aiTranslateStore.setPeekOriginal(!peekOriginal)}
                class="gpu-press flex min-h-[32px] items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] font-medium"
                style="border-color: {peekOriginal ? 'var(--accent)' : 'var(--border)'}; background: {peekOriginal
                  ? 'color-mix(in srgb, var(--accent) 16%, var(--surface))'
                  : 'var(--surface)'}; color: {peekOriginal ? 'var(--accent)' : 'var(--text)'};"
              >
                {#if peekOriginal}
                  <EyeOff size={12} />
                {:else}
                  <Eye size={12} />
                {/if}
                <span>{t.a11yPeekOriginalLabel}</span>
              </button>

              <label class="flex items-center gap-1 text-[11px]">
                <Globe size={12} style="color: var(--text-muted);" />
                <select
                  value={aiTranslateStore.effectiveTargetLang}
                  onchange={(e) => {
                    const val = (e.currentTarget as HTMLSelectElement).value as Language;
                    void aiTranslateStore.setTargetLanguage(val);
                  }}
                  class="min-h-[32px] rounded-lg border px-2 py-1 text-[11px] outline-none focus:border-[var(--accent)]"
                  style="border-color: var(--border); background: var(--surface); color: var(--text);"
                >
                  {#each LANGUAGE_OPTIONS as opt (opt.code)}
                    <option value={opt.code}>{opt.label}</option>
                  {/each}
                </select>
              </label>
            </div>
          {/if}
        </div>

        <!-- Series Context & Character Glossary Prompt: ONLY shown for AI Local (hidden in GG Translate mode) -->
        {#if activeEngine === "ai_local"}
          <div class="flex flex-col gap-1.5">
            <div class="flex items-center justify-between text-[11px]">
              <span class="font-semibold" style="color: var(--text);">{t.aiMainContextLabel}</span>
              <span
                class="tabular-nums"
                style="color: {contextDraft.length >= MAX_CONTEXT_CHARS ? 'var(--accent)' : 'var(--text-muted)'};"
              >
                {contextDraft.length} / {MAX_CONTEXT_CHARS}
              </span>
            </div>

            <textarea
              bind:value={contextDraft}
              oninput={() => {
                contextDirty = true;
              }}
              maxlength={MAX_CONTEXT_CHARS}
              rows={4}
              placeholder={t.aiMainContextPlaceholder}
              class="w-full resize-y rounded-xl border p-2.5 text-[11px] leading-snug outline-none focus:border-[var(--accent)]"
              style="border-color: var(--border); background: var(--surface-subtle); color: var(--text);"
            ></textarea>

            <div class="flex items-center justify-between gap-2 pt-0.5">
              <span class="text-[11px] font-medium" style="color: var(--text-muted);">
                {t.aiNewCharPromptToggle}
              </span>
              <SquishSwitch
                checked={newCharPromptOn}
                onchange={(checked) =>
                  void settingsStore.update((d) => {
                    d.accessibility.newCharacterPromptEnabled = checked;
                  })}
              />
            </div>

            <div class="flex items-center gap-1.5 pt-1">
              <button
                type="button"
                disabled={seriesId <= 0 || rescanning}
                onclick={() => void handleRescanContext()}
                class="gpu-press flex min-h-[36px] shrink-0 items-center justify-center gap-1 rounded-xl border px-3 py-1.5 text-[11px] font-medium disabled:opacity-45"
                style="border-color: var(--border); background: var(--surface-subtle); color: var(--text);"
              >
                <RefreshCw size={12} class={rescanning ? "animate-spin" : ""} />
                <span>{t.aiRescanContext}</span>
              </button>

              <button
                type="button"
                disabled={savingContext || !activePageToken}
                onclick={() => void handleSaveAndRetranslate()}
                class="gpu-press flex min-h-[36px] min-w-0 flex-1 items-center justify-center gap-1.5 rounded-xl px-3 py-1.5 text-[11px] font-semibold disabled:opacity-45"
                style="background: var(--accent); color: var(--accent-fg);"
              >
                <RotateCw size={12} class="shrink-0 {savingContext ? 'animate-spin' : ''}" />
                <span class="truncate">{t.aiSaveAndRetranslate}</span>
              </button>
            </div>
          </div>
        {:else if translateOn && activePageToken}
          <button
            type="button"
            disabled={retranslatingGg}
            onclick={() => void handleRetranslateGg()}
            class="gpu-press flex min-h-[36px] w-full items-center justify-center gap-1.5 rounded-xl px-3 py-1.5 text-[11px] font-semibold disabled:opacity-45"
            style="background: var(--accent); color: var(--accent-fg);"
          >
            <RotateCw size={12} class={retranslatingGg ? "animate-spin" : ""} />
            <span>{t.aiRetranslatePageBtn}</span>
          </button>
        {/if}

        {#if pageError}
          <div
            class="flex items-start justify-between gap-2 rounded-xl border px-2.5 py-2 text-[11px]"
            style="border-color: color-mix(in srgb, var(--danger) 40%, var(--border)); background: color-mix(in srgb, var(--danger) 12%, var(--surface)); color: var(--danger);"
          >
            <div class="flex min-w-0 items-start gap-1.5">
              <AlertCircle size={13} class="mt-0.5 shrink-0" />
              <span class="break-words leading-snug">{pageError}</span>
            </div>
            {#if activePageToken}
              <button
                type="button"
                onclick={() =>
                  void aiTranslateStore.retryPage(activePageToken, !translateOn, {
                    seriesId,
                    chapterId,
                    pageIndex,
                  })}
                class="gpu-press flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border"
                style="border-color: color-mix(in srgb, var(--danger) 35%, transparent); background: var(--surface);"
                aria-label={t.retry}
                title={t.retry}
              >
                <RotateCw size={12} />
              </button>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>
