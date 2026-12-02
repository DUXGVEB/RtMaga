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
    RefreshCw,
    RotateCw,
    ScanSearch,
    Sparkles,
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

  const MAX_CONTEXT_CHARS = 300;

  const t = $derived(settingsStore.t);
  const a11y = $derived(settingsStore.value.accessibility);
  const bubbleOn = $derived(a11y.bubbleAutoZoom);
  const translateOn = $derived(a11y.aiTranslationOverlay);
  const newCharPromptOn = $derived(a11y.newCharacterPromptEnabled ?? true);
  const anyActive = $derived(bubbleOn || translateOn);
  const peekOriginal = $derived(aiTranslateStore.peekOriginal);
  const activeEngine = $derived(aiTranslateStore.activeEngine);
  const effectiveEngine = $derived(aiTranslateStore.effectiveEngine);
  const isFallbackToGg = $derived(aiTranslateStore.isFallbackToGg);
  const ocrReady = $derived(aiTranslateStore.ocrReady);
  const translationPaused = $derived(aiTranslateStore.translationPaused);
  const tier2Supported = $derived(aiTranslateStore.tier2Supported);
  const tier2Ready = $derived(aiTranslateStore.tier2Ready);
  const downloading = $derived(aiTranslateStore.downloading);
  const progress = $derived(aiTranslateStore.downloadProgress);
  const busyWorking = $derived(aiTranslateStore.isTranslating);
  const pageError = $derived(anyActive ? aiTranslateStore.getPageError(activePageToken) : null);
  const missingPacks = $derived(
    translateOn ? aiTranslateStore.getPageMissingPacks(activePageToken) : []
  );

  let contextDraft = $state("");
  let savingContext = $state(false);
  let rescanning = $state(false);

  $effect(() => {
    const serverCtx = aiTranslateStore.seriesContext?.mainContext ?? "";
    contextDraft = serverCtx.slice(0, MAX_CONTEXT_CHARS);
  });

  const pillLabel = $derived(
    isFallbackToGg
      ? t.aiPillGgFallbackBadge
      : effectiveEngine === "ai_local"
        ? t.aiPillLocalBadge
        : t.aiPillGgBadge
  );

  const activeEngineDisplay = $derived(
    isFallbackToGg
      ? t.aiPillGgFallbackBadge
      : effectiveEngine === "ai_local"
        ? t.aiPillLocalBadge
        : t.aiPillGgBadge
  );

  function stopEvt(e: Event) {
    e.stopPropagation();
  }

  function togglePopover(e: MouseEvent) {
    e.stopPropagation();
    open = !open;
    if (open) {
      void aiTranslateStore.init();
      if (seriesId > 0) {
        void aiTranslateStore.loadSeriesContext(seriesId);
      }
    }
  }

  async function handleEngineSelect(engine: TranslationEngine) {
    if (engine === activeEngine) return;
    await aiTranslateStore.setEngine(engine);
  }

  async function handleRescanContext() {
    if (seriesId <= 0 || rescanning) return;
    rescanning = true;
    try {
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
      }
      if (activePageToken) {
        await aiTranslateStore.retranslatePage(activePageToken, {
          seriesId,
          chapterId,
          pageIndex,
        });
      }
      onRetranslateCurrentPage?.();
    } finally {
      savingContext = false;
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
    class="gpu-press flex h-8 items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-semibold transition-colors"
    style="border-color: {anyActive || open ? 'var(--accent)' : 'var(--border)'}; background: {anyActive || open
      ? 'color-mix(in srgb, var(--accent) 14%, var(--bg-surface))'
      : 'var(--bg-subtle)'}; color: {anyActive || open ? 'var(--accent)' : 'var(--text-primary)'};"
  >
    {#if busyWorking || downloading || rescanning}
      <Loader2 size={12} class="animate-spin" style="color: var(--accent);" />
    {:else}
      <Sparkles size={12} style="color: {anyActive ? 'var(--accent)' : 'currentColor'};" />
    {/if}
    <span class="hidden sm:inline">{pillLabel}</span>
    <span class="sm:hidden">{activeEngine === "ai_local" ? "AI" : "GG"}</span>
  </button>

  {#if open}
    <div
      transition:popoverPop|local={{ duration: 150, y: -6 }}
      role="dialog"
      aria-label={t.a11yAiToolsTitle}
      class="glass-chrome absolute top-10 z-45 flex w-72 max-w-[calc(100dvw-1.5rem)] flex-col gap-2.5 rounded-2xl border p-3 text-xs {oneHandedMode === 'right'
        ? 'left-0'
        : 'right-0'}"
      style="border-color: var(--border); box-shadow: var(--shadow-lg);"
    >
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-1.5 font-semibold">
          <Sparkles size={13} style="color: var(--accent);" />
          <span>{t.a11yAiToolsTitle}</span>
        </div>
        <div class="flex items-center gap-1">
          {#if onOpenAccessibilitySettings}
            <button
              type="button"
              onclick={() => {
                open = false;
                onOpenAccessibilitySettings();
              }}
              class="gpu-press flex h-6 w-6 items-center justify-center rounded-lg opacity-75 hover:opacity-100"
              style="color: var(--accent);"
              title={t.settingsTabAccessibility}
              aria-label={t.settingsTabAccessibility}
            >
              <ExternalLink size={12} />
            </button>
          {/if}
          <button
            type="button"
            onclick={() => (open = false)}
            class="gpu-press flex h-6 w-6 items-center justify-center rounded-lg opacity-70 hover:opacity-100"
            aria-label={t.cancel}
          >
            <X size={13} />
          </button>
        </div>
      </div>

      <!-- Engine Toggle: GG Translate vs AI Local -->
      <div class="grid grid-cols-2 gap-1.5">
        <button
          type="button"
          onclick={() => void handleEngineSelect("gg_translate")}
          class="gpu-press flex flex-col items-start rounded-xl border px-2.5 py-1.5 text-left transition-colors"
          style="border-color: {activeEngine === 'gg_translate' ? 'var(--accent)' : 'var(--border)'}; background: {activeEngine === 'gg_translate'
            ? 'color-mix(in srgb, var(--accent) 12%, transparent)'
            : 'var(--bg-subtle)'};"
        >
          <span class="font-semibold" style="color: var(--text-primary);">{t.aiEngineGgLabel}</span>
          <span class="text-[10px]" style="color: var(--text-muted);">{t.aiEngineGgDesc}</span>
        </button>

        <button
          type="button"
          disabled={!tier2Supported}
          onclick={() => void handleEngineSelect("ai_local")}
          class="gpu-press flex flex-col items-start rounded-xl border px-2.5 py-1.5 text-left transition-colors disabled:opacity-45"
          style="border-color: {activeEngine === 'ai_local' ? 'var(--accent)' : 'var(--border)'}; background: {activeEngine === 'ai_local'
            ? 'color-mix(in srgb, var(--accent) 12%, transparent)'
            : 'var(--bg-subtle)'};"
        >
          <span class="flex items-center gap-1 font-semibold" style="color: var(--text-primary);">
            {t.aiEngineLocalLabel}
            {#if !tier2Ready && tier2Supported}
              <Download size={10} style="color: var(--accent);" />
            {/if}
          </span>
          <span class="text-[10px]" style="color: var(--text-muted);">{t.aiEngineLocalDesc}</span>
        </button>
      </div>

      <!-- Engine Status Strip: Actual Running Engine + OCR + Local AI Readiness -->
      <div
        class="flex flex-wrap items-center justify-between gap-1.5 rounded-xl border px-2.5 py-1.5 text-[10px]"
        style="border-color: var(--border); background: var(--bg-subtle); color: var(--text-muted);"
      >
        <span class="font-semibold" style="color: {isFallbackToGg ? 'var(--accent)' : 'var(--text-primary)'};">
          {t.aiStatusActiveEngine(activeEngineDisplay)}
        </span>
        <div class="flex items-center gap-2">
          <span>{ocrReady ? t.aiStatusOcrReady : t.aiStatusOcrMissing}</span>
          <span>·</span>
          {#if tier2Ready}
            <span>{t.aiStatusLocalModelReady}</span>
          {:else if tier2Supported && !downloading}
            <button
              type="button"
              onclick={() => void aiTranslateStore.downloadTier2()}
              class="inline-flex items-center gap-1 font-medium underline"
              style="color: var(--accent);"
            >
              <Download size={10} />
              <span>{t.aiStatusLocalModelMissing}</span>
            </button>
          {:else}
            <span>{t.aiStatusLocalModelMissing}</span>
          {/if}
        </div>
      </div>

      {#if translationPaused}
        <button
          type="button"
          onclick={() => aiTranslateStore.resumeTranslation()}
          class="gpu-press flex items-center justify-center gap-1.5 rounded-xl border px-2.5 py-1.5 text-[11px] font-semibold"
          style="border-color: var(--accent); background: color-mix(in srgb, var(--accent) 12%, transparent); color: var(--accent);"
        >
          <RotateCw size={11} />
          <span>{t.aiResumeTranslation}</span>
        </button>
      {/if}

      <!-- Quick Toggles: AI Overlay, Bubble Auto-Zoom, Peek Original, Target Language -->
      <div class="flex flex-col gap-1.5 rounded-xl border p-2" style="border-color: var(--border); background: var(--bg-subtle);">
        <div class="flex items-center justify-between gap-2">
          <span class="flex items-center gap-1.5 font-medium">
            <Languages size={12} style="color: var(--accent);" />
            {t.a11yAiTranslateTitle}
          </span>
          <SquishSwitch
            checked={translateOn}
            onchange={(checked) => void aiTranslateStore.requestToggleTranslation(checked)}
          />
        </div>

        <div class="flex items-center justify-between gap-2">
          <span class="flex items-center gap-1.5 font-medium">
            <ScanSearch size={12} style="color: var(--accent);" />
            {t.a11yBubbleZoomTitle}
          </span>
          <SquishSwitch
            checked={bubbleOn}
            onchange={(checked) => void aiTranslateStore.requestToggleBubbleZoom(checked)}
          />
        </div>

        {#if translateOn}
          <div class="flex items-center justify-between gap-2 pt-0.5">
            <button
              type="button"
              onclick={() => aiTranslateStore.setPeekOriginal(!peekOriginal)}
              class="gpu-press flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium"
              style="background: {peekOriginal ? 'color-mix(in srgb, var(--accent) 16%, transparent)' : 'var(--bg-surface)'}; color: {peekOriginal ? 'var(--accent)' : 'var(--text-primary)'};"
            >
              {#if peekOriginal}
                <EyeOff size={11} />
              {:else}
                <Eye size={11} />
              {/if}
              <span>{t.a11yPeekOriginalLabel}</span>
            </button>

            <label class="flex items-center gap-1 text-[11px]">
              <Globe size={11} style="color: var(--text-muted);" />
              <select
                value={aiTranslateStore.effectiveTargetLang}
                onchange={(e) => {
                  const val = (e.currentTarget as HTMLSelectElement).value as Language;
                  void aiTranslateStore.setTargetLanguage(val);
                }}
                class="rounded-lg border px-1.5 py-0.5 text-[11px] outline-none"
                style="border-color: var(--border); background: var(--bg-surface); color: var(--text-primary);"
              >
                {#each LANGUAGE_OPTIONS as opt (opt.code)}
                  <option value={opt.code}>{opt.label}</option>
                {/each}
              </select>
            </label>
          </div>
        {/if}
      </div>

      <!-- Series Context Textarea (300 chars max) + Re-scan + New Character Prompt -->
      <div class="flex flex-col gap-1.5">
        <div class="flex items-center justify-between text-[11px]">
          <span class="font-medium" style="color: var(--text-primary);">{t.aiMainContextLabel}</span>
          <span
            class="tabular-nums"
            style="color: {contextDraft.length >= MAX_CONTEXT_CHARS ? 'var(--accent)' : 'var(--text-muted)'};"
          >
            {contextDraft.length} / {MAX_CONTEXT_CHARS}
          </span>
        </div>

        <textarea
          bind:value={contextDraft}
          maxlength={MAX_CONTEXT_CHARS}
          rows={3}
          placeholder={t.aiMainContextPlaceholder}
          class="w-full resize-none rounded-xl border p-2 text-[11px] leading-snug outline-none"
          style="border-color: var(--border); background: var(--bg-subtle); color: var(--text-primary);"
        ></textarea>

        <div class="flex items-center justify-between gap-2 pt-0.5">
          <span class="text-[11px]" style="color: var(--text-muted);">{t.aiNewCharPromptToggle}</span>
          <SquishSwitch
            checked={newCharPromptOn}
            onchange={(checked) =>
              void settingsStore.update((d) => {
                d.accessibility.newCharacterPromptEnabled = checked;
              })}
          />
        </div>

        <div class="flex items-center gap-1.5 pt-0.5">
          <button
            type="button"
            disabled={seriesId <= 0 || rescanning}
            onclick={() => void handleRescanContext()}
            class="gpu-press flex items-center justify-center gap-1 rounded-xl border px-2.5 py-1.5 text-[11px] font-medium disabled:opacity-45"
            style="border-color: var(--border); background: var(--bg-subtle); color: var(--text-primary);"
          >
            <RefreshCw size={11} class={rescanning ? "animate-spin" : ""} />
            <span>{t.aiRescanContext}</span>
          </button>

          <button
            type="button"
            disabled={savingContext || !activePageToken}
            onclick={() => void handleSaveAndRetranslate()}
            class="gpu-press flex flex-1 items-center justify-center gap-1 rounded-xl px-2.5 py-1.5 text-[11px] font-semibold disabled:opacity-45"
            style="background: var(--accent); color: var(--accent-fg);"
          >
            <RotateCw size={11} class={savingContext ? "animate-spin" : ""} />
            <span>{t.aiSaveAndRetranslate}</span>
          </button>
        </div>
      </div>

      {#if downloading && progress}
        <div class="flex flex-col gap-1 text-[10px]" style="color: var(--text-muted);">
          <div class="flex justify-between">
            <span>{t.a11yStatusDownloading}</span>
            <span>{Math.round(progress.percent)}%</span>
          </div>
          <div class="h-1.5 w-full overflow-hidden rounded-full" style="background: var(--bg-subtle);">
            <div
              class="h-full transition-all duration-200"
              style="width: {Math.min(100, Math.max(0, progress.percent))}%; background: var(--accent);"
            ></div>
          </div>
        </div>
      {/if}

      {#if pageError}
        <div class="flex items-start gap-1.5 rounded-xl border px-2 py-1.5 text-[10px]" style="border-color: rgba(239,68,68,0.35); background: rgba(239,68,68,0.08); color: #ef4444;">
          <AlertCircle size={12} class="mt-0.5 shrink-0" />
          <span class="leading-snug">{pageError}</span>
        </div>
      {/if}

      {#if missingPacks.length > 0}
        <div class="text-[10px]" style="color: var(--text-muted);">
          {t.a11yMissingPackStatus}
        </div>
      {/if}
    </div>
  {/if}
</div>
