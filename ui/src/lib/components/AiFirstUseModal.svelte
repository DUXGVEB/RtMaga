<script lang="ts">
  import { Download, Sparkles, X, Zap } from "lucide-svelte";
  import { onMount } from "svelte";
  import { adaptiveOverlay, backdropFade } from "../motion";
  import { aiTranslateStore } from "../stores/aiTranslate.svelte";
  import { deviceEnv } from "../stores/deviceEnv.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";

  const t = $derived(settingsStore.t);
  const open = $derived(aiTranslateStore.firstUseModalOpen);
  const tier2Supported = $derived(aiTranslateStore.tier2Supported);
  const tier2Bytes = $derived(aiTranslateStore.tier2Model?.requiredBytes ?? 1_455_437_792);

  function formatGb(bytes: number): string {
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }

  onMount(() => {
    const unregister = router.registerBackInterceptor(() => {
      if (aiTranslateStore.firstUseModalOpen) {
        aiTranslateStore.dismissFirstUseModal();
        return true;
      }
      return false;
    });
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      if (aiTranslateStore.firstUseModalOpen) {
        e.preventDefault();
        e.stopImmediatePropagation();
        aiTranslateStore.dismissFirstUseModal();
      }
    };
    window.addEventListener("keydown", onKeydown, { capture: true });
    return () => {
      unregister();
      window.removeEventListener("keydown", onKeydown, { capture: true });
    };
  });
</script>

{#if open}
  <div
    class="fixed inset-0 z-[90] flex items-end justify-center p-0 sm:items-center sm:p-4"
    style="padding-top: max(1rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    role="dialog"
    tabindex="-1"
    aria-modal="true"
    aria-labelledby="ai-first-use-title"
    onpointerdown={(e) => e.stopPropagation()}
    ontouchstart={(e) => e.stopPropagation()}
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local
      onclick={(e) => {
        e.stopPropagation();
        aiTranslateStore.dismissFirstUseModal();
      }}
      class="modal-backdrop fixed inset-0"
    ></div>

    <div
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      class="modal-cq relative z-10 flex w-full max-w-md flex-col gap-4 rounded-t-3xl border-t p-5 sm:rounded-2xl sm:border"
      style="background-color: var(--surface); border-color: var(--border); box-shadow: var(--shadow-lg); padding-bottom: max(1.25rem, var(--safe-bottom));"
    >
      <div class="sheet-handle -mt-2 sm:hidden" aria-hidden="true"></div>

      <div class="flex items-start justify-between gap-3">
        <div class="flex items-start gap-3">
          <span
            class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl"
            style="background-color: var(--accent-soft); color: var(--accent);"
          >
            <Sparkles size={20} />
          </span>
          <div>
            <h3 id="ai-first-use-title" class="text-base font-bold">{t.a11yFirstUseTitle}</h3>
            <p class="mt-1 text-xs leading-relaxed" style="color: var(--text-muted);">
              {t.a11yFirstUseBody}
            </p>
          </div>
        </div>
        <button
          type="button"
          onclick={() => aiTranslateStore.dismissFirstUseModal()}
          class="gpu-press flex h-9 w-9 shrink-0 items-center justify-center rounded-xl opacity-75 hover:opacity-100"
          aria-label={t.cancel}
        >
          <X size={16} />
        </button>
      </div>

      <div class="flex flex-col gap-2">
        <button
          type="button"
          onclick={() => void aiTranslateStore.confirmFirstUseWithLite()}
          class="btn-3d btn-3d-accent gpu-press flex min-h-[46px] w-full items-center justify-between gap-2 rounded-xl px-4 py-2.5 text-xs font-semibold"
          style="background-color: var(--accent); color: var(--accent-fg);"
        >
          <span class="inline-flex items-center gap-2">
            <Zap size={15} />
            <span>{t.a11yFirstUseUseLite}</span>
          </span>
          <span class="rounded-full bg-white/20 px-2 py-0.5 text-[10px] font-semibold">
            {t.a11yStatusReady}
          </span>
        </button>

        {#if tier2Supported}
          <button
            type="button"
            onclick={() => void aiTranslateStore.confirmFirstUseWithTier2()}
            class="btn-3d btn-3d-surface gpu-press flex min-h-[46px] w-full items-center justify-between gap-2 rounded-xl border px-4 py-2.5 text-xs font-semibold"
            style="border-color: var(--border); background-color: var(--surface-subtle); color: var(--text);"
          >
            <span class="inline-flex items-center gap-2">
              <Download size={15} style="color: var(--accent);" />
              <span>{t.a11yFirstUseDownloadTier2}</span>
            </span>
            <span class="text-[11px] tabular-nums" style="color: var(--text-muted);">
              {aiTranslateStore.tier2Ready ? t.a11yStatusReady : formatGb(tier2Bytes)}
            </span>
          </button>
        {/if}
      </div>
    </div>
  </div>
{/if}
