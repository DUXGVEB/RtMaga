<script lang="ts">
  import { getCanvasWarningButtonTheme } from "../engineTuneModel";
  import { getEngineTuneStrings } from "../engineTuneStrings";
  import { engineTuneStore } from "../stores/engineTune.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import GlassDialog from "./GlassDialog.svelte";

  const s = $derived(getEngineTuneStrings(settingsStore.value.language));
  const pendingLevel = $derived(engineTuneStore.pendingLevelConfirm);
  const canvasWarn = $derived(engineTuneStore.canvasWarningCtx);
  const suggestion = $derived(engineTuneStore.webViewSuggestion);
  const btnTheme = $derived(getCanvasWarningButtonTheme(settingsStore.resolvedTheme));
</script><GlassDialog
  open={Boolean(pendingLevel)}
  onClose={() => engineTuneStore.cancelLevelConfirm()}
  zIndex={145}
>
  {#if pendingLevel}
    <h2 class="text-[16px] font-bold" style="color: var(--text);">
      {s.tuneEngineLabel}
    </h2>
    <p class="mt-2 text-[13.5px] leading-relaxed" style="color: var(--text-muted);">
      {pendingLevel.ctx.kind === "manga"
        ? s.mangaScopeWarning
        : pendingLevel.ctx.kind === "chapter"
          ? s.chapterScopeWarning
          : s.sourceScopeWarning}
    </p>
    <div class="mt-5 flex justify-end gap-2">
      <button
        type="button"
        onclick={() => engineTuneStore.cancelLevelConfirm()}
        class="btn-secondary h-10 rounded-[12px] px-4 text-[13px] font-semibold"
      >
        {s.cancelBtn}
      </button>
      <button
        type="button"
        onclick={() => void engineTuneStore.proceedLevelConfirm(false)}
        class="btn-primary h-10 rounded-[12px] px-4 text-[13px] font-semibold"
      >
        {s.continueBtn}
      </button>
    </div>
  {/if}
</GlassDialog>

<GlassDialog
  open={Boolean(canvasWarn)}
  onClose={() => engineTuneStore.cancelCanvasReportWarning()}
  zIndex={146}
>
  {#if canvasWarn}
    <h2 class="text-[16px] font-bold" style="color: var(--text);">
      {s.reportWrongLabel}
    </h2>
    <p class="mt-2 text-[13.5px] leading-relaxed" style="color: var(--text-muted);">
      {s.canvasReportWrongWarning}
    </p>
    <div class="mt-5 flex items-center justify-between gap-2">
      <button
        type="button"
        onclick={() => engineTuneStore.continueCanvasReportWarning()}
        class="btn-secondary h-10 flex-1 rounded-[12px] px-4 text-[13px] font-semibold"
      >
        {s.continueBtn}
      </button>
      <button
        type="button"
        onclick={() => engineTuneStore.cancelCanvasReportWarning()}
        class="h-10 flex-1 rounded-[12px] px-4 text-[13px] font-bold"
        style="background-color: {btnTheme.cancelBg}; color: {btnTheme.cancelFg};"
      >
        {s.cancelBtn}
      </button>
    </div>
  {/if}
</GlassDialog>

<GlassDialog
  open={Boolean(suggestion)}
  onClose={() => engineTuneStore.dismissWebViewSuggestion()}
  zIndex={147}
>
  {#if suggestion}
    <h2 class="text-[16px] font-bold" style="color: var(--text);">
      {s.reportWrongLabel}
    </h2>
    <p class="mt-2 text-[13.5px] leading-relaxed" style="color: var(--text-muted);">
      {suggestion.message}
    </p>
    <div class="mt-5 flex justify-end gap-2">
      <button
        type="button"
        onclick={() => engineTuneStore.dismissWebViewSuggestion()}
        class="btn-secondary h-10 rounded-[12px] px-4 text-[13px] font-semibold"
      >
        {s.cancelBtn}
      </button>
      <button
        type="button"
        onclick={() => void engineTuneStore.acceptWebViewSuggestion()}
        class="btn-primary h-10 rounded-[12px] px-4 text-[13px] font-semibold"
      >
        {s.openInWebViewBtn}
      </button>
    </div>
  {/if}
</GlassDialog>
