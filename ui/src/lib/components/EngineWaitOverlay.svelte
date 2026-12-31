<script lang="ts">
  import { Loader2, OctagonX } from "lucide-svelte";
  import { api } from "../api";
  import { formatElapsedTimer } from "../engineTuneModel";
  import { getEngineTuneStrings } from "../engineTuneStrings";
  import { bodyPortal } from "../portal";
  import { engineTuneStore } from "../stores/engineTune.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";

  const s = $derived(getEngineTuneStrings(settingsStore.value.language));
  const open = $derived(engineTuneStore.waitingOpen);
  const note = $derived(engineTuneStore.waitingNote);
  const elapsed = $derived(formatElapsedTimer(engineTuneStore.waitingElapsedSecs));

  $effect(() => {
    if (!open) return;
    const unregisterBack = router.registerBackInterceptor(() => true);
    void api.setKeepScreenOn(true).catch(() => {});
    return () => {
      unregisterBack();
      void api.setKeepScreenOn(settingsStore.value.reader.behavior.keepScreenOn).catch(() => {});
    };
  });
</script>{#if open}
  <div
    use:bodyPortal={{ zIndex: 170 }}
    class="fixed inset-0 z-[170] flex flex-col items-center justify-center px-6 text-center select-none"
    style="background-color: rgba(8, 10, 16, 0.82); backdrop-filter: blur(14px); touch-action: none;"
    role="alertdialog"
    aria-modal="true"
  >
    <Loader2 size={36} class="animate-spin" style="color: #ffffff;" />

    <div class="mt-3 text-[24px] font-bold tabular-nums" style="color: #ffffff;">
      {elapsed}
    </div>

    <p class="mt-3 max-w-[320px] text-[14px] font-semibold leading-snug" style="color: #ffffff;">
      {s.waitDoNotExitWarning}
    </p>

    {#if note}
      <p class="mt-2 max-w-[320px] text-[12.5px] leading-snug" style="color: rgba(255,255,255,0.78);">
        {note}
      </p>
    {/if}

    <button
      type="button"
      onclick={() => void engineTuneStore.forceStop("user_force_stop")}
      class="mt-8 flex h-16 min-w-[220px] items-center justify-center gap-2.5 rounded-[20px] px-8 text-[17px] font-extrabold shadow-2xl active:scale-95"
      style="background-color: #dc2626; color: #ffffff;"
    >
      <OctagonX size={22} strokeWidth={2.3} />
      <span>{s.forceStopBtn}</span>
    </button>
  </div>
{/if}
