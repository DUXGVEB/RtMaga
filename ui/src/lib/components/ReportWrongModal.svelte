<script lang="ts">
  import { Check, RotateCcw, X } from "lucide-svelte";
  import { getTargetSpecs, hasPickedSamples } from "../engineTuneModel";
  import { getEngineTuneStrings } from "../engineTuneStrings";
  import { engineTuneStore } from "../stores/engineTune.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import GlassDialog from "./GlassDialog.svelte";

  const s = $derived(getEngineTuneStrings(settingsStore.value.language));
  const ctx = $derived(engineTuneStore.reportWrongCtx);
  const specs = $derived(ctx ? getTargetSpecs(ctx.kind) : []);
  const picked = $derived(engineTuneStore.pickedByTarget);
  const hasAnyPicked = $derived(hasPickedSamples(picked));
  const cachedState = $derived(ctx ? engineTuneStore.getCachedState(ctx.url, ctx.kind) : null);

  function labelFor(key: string): string {
    if (!ctx) return key;
    const map = (ctx.kind === "manga" ? s.mangaTargets : s.sourceTargets) as Record<string, string>;
    return map[key] ?? key;
  }

  function countFor(key: string): number {
    return picked[key]?.length ?? 0;
  }
</script><GlassDialog open={Boolean(ctx)} onClose={() => engineTuneStore.closeReportWrong()} zIndex={145}>
  {#if ctx}
    <h2 class="text-[16px] font-bold" style="color: var(--text);">
      {s.reportWrongTitle}
    </h2>
    <p class="mt-1 text-[12.5px] leading-snug" style="color: var(--text-muted);">
      {s.reportWrongHint}
    </p>

    <div class="mt-3 flex max-h-[52dvh] flex-col gap-1.5 overflow-y-auto pr-0.5">
      {#each specs as spec (spec.key)}
        {@const cnt = countFor(spec.key)}
        {@const done = cnt >= spec.requiredSamples}
        <div
          class="flex w-full items-stretch overflow-hidden rounded-[12px]"
          style="background-color: var(--surface-inset); border: 1px solid {done ? '#16a34a' : 'var(--divider)'}; color: var(--text);"
        >
          <button
            type="button"
            onclick={() => void engineTuneStore.pickTarget(spec.key)}
            class="flex min-w-0 flex-1 items-center justify-between gap-2 px-3.5 py-2.5 text-left text-[13.5px] font-medium"
          >
            <span class="truncate">{labelFor(spec.key)}</span>
            <span class="flex shrink-0 items-center gap-1.5 text-[12px] font-semibold">
              {#if spec.requiredSamples > 1}
                <span class="tabular-nums opacity-70">{Math.min(cnt, spec.requiredSamples)}/{spec.requiredSamples}</span>
              {/if}
              {#if done}
                <span class="flex h-5 w-5 items-center justify-center rounded-full bg-[#16a34a] text-white">
                  <Check size={13} strokeWidth={2.6} />
                </span>
              {/if}
            </span>
          </button>
          {#if cnt > 0}
            <button
              type="button"
              onclick={() => engineTuneStore.clearPickedTarget(spec.key)}
              aria-label={s.clearTargetBtn}
              title={s.clearTargetBtn}
              class="flex shrink-0 items-center justify-center border-l px-2.5 transition-opacity hover:opacity-100 opacity-75"
              style="border-color: var(--divider); color: var(--text-muted);"
            >
              <X size={14} />
            </button>
          {/if}
        </div>
      {/each}
    </div>

    {#if hasAnyPicked}
      <button
        type="button"
        onclick={() => engineTuneStore.clearAllPickedTargets()}
        class="mt-2.5 flex w-full items-center justify-center gap-1.5 rounded-[12px] py-2 text-[12.5px] font-semibold"
        style="background-color: var(--chip-bg); color: var(--text);"
      >
        <X size={13} />
        <span>{s.clearAllPickedBtn}</span>
      </button>
    {/if}

    {#if !ctx.isCanvas && cachedState?.hasPreviousFilter}
      <button
        type="button"
        onclick={() => void engineTuneStore.restorePreviousRule()}
        class="mt-3 flex w-full items-center justify-center gap-1.5 rounded-[12px] py-2 text-[12.5px] font-semibold"
        style="background-color: var(--chip-bg); color: var(--text);"
      >
        <RotateCcw size={13} />
        <span>{s.restoreOldRuleBtn}</span>
      </button>
    {/if}

    <div class="mt-4 flex justify-end gap-2">
      <button
        type="button"
        onclick={() => engineTuneStore.closeReportWrong()}
        class="btn-secondary h-10 rounded-[12px] px-4 text-[13px] font-semibold"
      >
        {s.cancelBtn}
      </button>
      <button
        type="button"
        onclick={() => void engineTuneStore.runReportWrongSearch(false)}
        class="btn-primary h-10 rounded-[12px] px-4 text-[13px] font-semibold"
      >
        {s.continueBtn}
      </button>
    </div>
  {/if}
</GlassDialog>
