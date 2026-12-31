<script lang="ts">
  import { Check, ChevronDown, Clock, FolderOpen, History, RefreshCw, Trash2, X } from "lucide-svelte";
  import { popoverPop, pressable } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import type { ExtensionHistoryItemView } from "../types";
  import LatticeLoader from "./LatticeLoader.svelte";

  let {
    items,
    busyId = null,
    onOpen,
    onRefresh,
    onDelete,
  }: {
    items: ExtensionHistoryItemView[];
    busyId?: number | null;
    onOpen: (item: ExtensionHistoryItemView) => void;
    onRefresh: (item: ExtensionHistoryItemView) => void;
    onDelete: (item: ExtensionHistoryItemView) => void;
  } = $props();

  const t = $derived(settingsStore.t);
  let expanded = $state(false);
  let confirmDeleteId = $state<number | null>(null);

  function formatTimestamp(ts: number): string {
    if (!ts) return "";
    try {
      return new Date(ts * 1000).toLocaleString(settingsStore.locale, {
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch {
      return "";
    }
  }
</script>

{#if items.length > 0}
  <section class="card-surface overflow-hidden">
    <button
      type="button"
      use:pressable
      onclick={() => {
        expanded = !expanded;
      }}
      aria-expanded={expanded}
      class="press-spring flex w-full items-center gap-2.5 px-4 py-3 text-left"
    >
      <span class="icon-tile h-[32px] w-[32px] shrink-0">
        <History size={15} strokeWidth={1.9} style="color: var(--text-muted);" />
      </span>
      <div class="min-w-0 flex-1">
        <div class="truncate text-[13px] font-bold" style="color: var(--text);">
          {t.extUrlHistoryTitle}
        </div>
        <div class="truncate text-[11px]" style="color: var(--text-muted);">
          {t.extUrlHistoryCountLabel(items.length)}
        </div>
      </div>
      <ChevronDown
        size={15}
        class="chevron-rot shrink-0"
        data-open={expanded ? "true" : "false"}
        style="color: var(--text-muted);"
      />
    </button>

    {#if expanded}
      <div class="border-t" style="border-color: var(--divider);">
        {#each items as item, idx (item.id)}
          {@const busy = busyId === item.id}
          {#if idx > 0}
            <div class="mx-4 h-px" style="background-color: var(--divider);"></div>
          {/if}
          <div class="flex flex-col gap-2 px-4 py-2.5">
            <div class="min-w-0">
              <div class="flex items-center justify-between gap-2">
                <span class="truncate text-[13px] font-bold" style="color: var(--text);">
                  {item.label}
                </span>
                <span class="chip-neutral shrink-0 px-2 py-0.5 text-[10.5px] font-semibold">
                  {t.extUrlSourceCountLabel(item.sourceCount)}
                </span>
              </div>
              <div class="truncate text-[11px]" style="color: var(--text-muted);">
                {item.inputUrl}
              </div>
              <div class="mt-0.5 flex items-center gap-1 text-[10.5px]" style="color: var(--text-subtle);">
                <Clock size={10} />
                <span>{t.extUrlLastFetchedLabel(formatTimestamp(item.lastFetchedAt))}</span>
              </div>
            </div>

            <div class="flex items-center gap-1.5">
              {#if confirmDeleteId === item.id}
                <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex min-w-0 flex-1 items-center gap-1.5">
                  <button
                    type="button"
                    use:pressable
                    disabled={busy}
                    onclick={() => {
                      confirmDeleteId = null;
                      onDelete(item);
                    }}
                    class="btn-destructive-text press-spring inline-flex h-[34px] min-w-0 flex-1 items-center justify-center gap-1 rounded-[10px] px-2.5 text-[11.5px] font-semibold disabled:opacity-50"
                  >
                    <Check size={13} />
                    <span class="truncate">{t.sourcesDeleteBtn}</span>
                  </button>
                  <button
                    type="button"
                    use:pressable
                    disabled={busy}
                    onclick={() => {
                      confirmDeleteId = null;
                    }}
                    class="btn-secondary press-spring inline-flex h-[34px] shrink-0 items-center justify-center gap-1 rounded-[10px] px-2.5 text-[11.5px] font-semibold"
                    style="color: var(--text-muted);"
                  >
                    <X size={13} />
                    <span>{t.cancel}</span>
                  </button>
                </div>
              {:else}
                <button
                  type="button"
                  use:pressable
                  disabled={busy}
                  onclick={() => onOpen(item)}
                  class="btn-secondary press-spring inline-flex h-[34px] min-w-0 flex-1 items-center justify-center gap-1.5 rounded-[10px] px-2.5 text-[11.5px] font-semibold disabled:opacity-50"
                >
                  {#if busy}
                    <LatticeLoader size="xs" tone="inherit" inline />
                  {:else}
                    <FolderOpen size={13} />
                  {/if}
                  <span class="truncate">{t.extUrlOpenHistoryBtn}</span>
                </button>

                <button
                  type="button"
                  use:pressable
                  disabled={busy}
                  onclick={() => onRefresh(item)}
                  aria-label={t.extUrlRefreshBtn}
                  class="btn-secondary press-spring inline-flex h-[34px] shrink-0 items-center justify-center gap-1 rounded-[10px] px-2.5 text-[11.5px] font-semibold disabled:opacity-50"
                  style="color: var(--text-muted);"
                >
                  <RefreshCw size={13} class={busy ? "animate-spin" : ""} />
                  <span>{t.extUrlRefreshBtn}</span>
                </button>

                <button
                  type="button"
                  use:pressable
                  disabled={busy}
                  onclick={() => {
                    confirmDeleteId = item.id;
                  }}
                  aria-label={t.sourcesDeleteBtn}
                  class="btn-destructive-text press-spring inline-flex h-[34px] w-[34px] shrink-0 items-center justify-center rounded-[10px] disabled:opacity-50"
                >
                  <Trash2 size={13} />
                </button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </section>
{/if}
