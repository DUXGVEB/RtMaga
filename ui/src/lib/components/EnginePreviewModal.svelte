<script lang="ts">
  import { imgProxyUrl } from "../api";
  import { resolvePreviewImageSrc, slicePreviewImages } from "../engineTuneModel";
  import { getEngineTuneStrings } from "../engineTuneStrings";
  import { bodyPortal } from "../portal";
  import { engineTuneStore } from "../stores/engineTune.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";

  const s = $derived(getEngineTuneStrings(settingsStore.value.language));
  const preview = $derived(engineTuneStore.previewState);
  const sliced = $derived(slicePreviewImages(preview?.diff.imageChanges ?? []));

  $effect(() => {
    if (!preview) return;
    return router.registerBackInterceptor(() => {
      engineTuneStore.cancelPreview();
      return true;
    });
  });
</script>{#if preview}
  <div
    use:bodyPortal={{ zIndex: 150 }}
    class="fixed inset-0 z-[150] flex items-center justify-center p-4"
    style="background-color: var(--scrim); backdrop-filter: blur(8px);"
    role="dialog"
    aria-modal="true"
  >
    <div
      class="card-surface flex max-h-[86dvh] w-full max-w-[400px] flex-col overflow-hidden rounded-[22px] p-4 shadow-2xl"
      style="background-color: var(--surface-elevated); border: 1px solid var(--divider);"
    >
      <div class="flex shrink-0 items-center justify-between gap-2">
        <h2 class="text-[16px] font-bold" style="color: var(--text);">
          {s.previewTitle}
        </h2>
        <div class="flex items-center gap-2 text-[11.5px] font-semibold">
          {#if preview.diff.addedCount > 0}
            <span class="rounded-full px-2 py-0.5" style="background-color: rgba(22,163,74,0.18); color: #16a34a;">
              +{preview.diff.addedCount} {s.previewAddedBadge}
            </span>
          {/if}
          {#if preview.diff.removedCount > 0}
            <span class="rounded-full px-2 py-0.5" style="background-color: rgba(220,38,38,0.18); color: #dc2626;">
              -{preview.diff.removedCount} {s.previewRemovedBadge}
            </span>
          {/if}
        </div>
      </div>

      <div class="mt-3 min-h-0 flex-1 overflow-hidden">
        {#if !preview.diff.hasChanges}
          <div
            class="flex h-28 items-center justify-center rounded-[14px] px-4 text-center text-[13.5px] font-medium"
            style="background-color: var(--surface-inset); color: var(--text-muted);"
          >
            {s.previewNoChanges}
          </div>
        {:else}
          {#if sliced.visible.length > 0}
            <div class="grid grid-cols-5 gap-1.5 overflow-hidden">
              {#each sliced.visible as item, idx (item.url + item.change + idx)}
                <div
                  class="relative aspect-[3/4] overflow-hidden rounded-[8px]"
                  style="background-color: var(--surface-inset); border: 1px solid var(--divider);"
                >
                  {#if item.url}
                    <img
                      src={resolvePreviewImageSrc(item.url, imgProxyUrl)}
                      alt={item.label ?? ""}
                      loading="eager"
                      class="h-full w-full object-cover"
                    />
                  {:else}
                    <div
                      class="flex h-full w-full items-center justify-center p-1 text-center text-[9px] leading-tight"
                      style="color: var(--text-muted);"
                    >
                      {item.label ?? ""}
                    </div>
                  {/if}
                  <span
                    class="absolute top-0.5 left-0.5 rounded px-1 py-0.2 text-[8.5px] font-bold leading-tight text-white"
                    style="background-color: {item.change === 'added' ? '#16a34a' : '#dc2626'};"
                  >
                    {item.change === "added" ? s.previewAddedBadge : s.previewRemovedBadge}
                  </span>
                </div>
              {/each}
            </div>

            {#if sliced.overflowLabel}
              <div class="mt-2.5 flex justify-start">
                <span
                  class="inline-flex rounded-[10px] px-2.5 py-1 text-[12px] font-bold tabular-nums"
                  style="background-color: var(--chip-bg); color: var(--text);"
                >
                  {sliced.overflowLabel}
                </span>
              </div>
            {/if}
          {/if}

          {#if preview.diff.textChanges.length > 0}
            <div
              class="mt-2.5 flex flex-col gap-1.5 rounded-[12px] p-2.5 text-[12px]"
              style="background-color: var(--surface-inset); color: var(--text);"
            >
              {#each preview.diff.textChanges.slice(0, 4) as tc (tc.fieldKey)}
                {#if tc.fieldKey === "added"}
                  <div class="flex items-start gap-2">
                    <span
                      class="mt-0.5 shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold leading-none text-white"
                      style="background-color: #16a34a;"
                    >
                      {s.previewAddedBadge}
                    </span>
                    <span class="min-w-0 flex-1 break-words leading-snug font-medium">
                      {tc.after || tc.before || "-"}
                    </span>
                  </div>
                {:else if tc.fieldKey === "removed"}
                  <div class="flex items-start gap-2">
                    <span
                      class="mt-0.5 shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold leading-none text-white"
                      style="background-color: #dc2626;"
                    >
                      {s.previewRemovedBadge}
                    </span>
                    <span class="min-w-0 flex-1 break-words leading-snug font-medium">
                      {tc.before || tc.after || "-"}
                    </span>
                  </div>
                {:else}
                  <div class="truncate">
                    <span class="font-semibold">{tc.fieldKey}:</span>
                    <span class="opacity-70">{tc.after || "-"}</span>
                  </div>
                {/if}
              {/each}
            </div>
          {/if}
        {/if}

        {#if preview.crossCheckPassed !== undefined && preview.crossCheckPassed !== null}
          <p class="mt-2 truncate text-[11.5px] font-medium" style="color: var(--text-muted);">
            {preview.crossCheckPassed
              ? s.previewCrossCheckPassed(preview.crossCheckCount ?? 0)
              : s.previewCrossCheckFailed}
          </p>
        {/if}
      </div>

      <div class="mt-3 flex shrink-0 justify-end gap-2 pt-1">
        <button
          type="button"
          onclick={() => engineTuneStore.cancelPreview()}
          class="btn-secondary h-10 rounded-[12px] px-4 text-[13px] font-semibold"
        >
          {s.cancelBtn}
        </button>
        <button
          type="button"
          onclick={() => void engineTuneStore.confirmPreview()}
          class="btn-primary h-10 rounded-[12px] px-4 text-[13px] font-semibold"
        >
          {s.confirmBtn}
        </button>
      </div>
    </div>
  </div>
{/if}
