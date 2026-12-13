<script lang="ts">
  import { X } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { isMetadataOnlyChapterUrl, isTachibkCatalogSite } from "../lib/comicFormats";
  import EmptyStateCard from "../lib/components/EmptyStateCard.svelte";
  import { pressable } from "../lib/motion";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import { updatesStore } from "../lib/stores/updates.svelte";
  import type { HistoryItemView } from "../lib/types";

  let loading = $state(!libraryCache.historyLoaded);
  const t = $derived(settingsStore.t);
  const items = $derived(libraryCache.history);

  async function load(showSpinner = false) {
    if (showSpinner && !libraryCache.historyLoaded) {
      loading = true;
    }
    try {
      const list = await api.listHistory();
      libraryCache.setHistory(list);
      updatesStore.setNewCountFromHistory(list.filter((it) => it.hasNew).length);
    } catch {
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load(!libraryCache.historyLoaded);
  });

  $effect(() => {
    void updatesStore.lastFound;
    if (updatesStore.lastFound.length > 0) {
      void load(false);
    }
  });

  function formatGroupLabel(unixSecs: number): string {
    const d = new Date(unixSecs * 1000);
    const now = new Date();
    const isToday =
      d.getFullYear() === now.getFullYear() &&
      d.getMonth() === now.getMonth() &&
      d.getDate() === now.getDate();
    if (isToday) return "Today";
    return `${d.getDate()}/${d.getMonth() + 1}/${d.getFullYear()}`;
  }

  function formatTime(unixSecs: number): string {
    return new Date(unixSecs * 1000).toLocaleTimeString(settingsStore.locale, {
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  const grouped = $derived.by(() => {
    const map = new Map<string, HistoryItemView[]>();
    const sorted = [...items].sort((a, b) => b.readAt - a.readAt);
    for (const item of sorted) {
      const label = formatGroupLabel(item.readAt);
      const bucket = map.get(label);
      if (bucket) {
        bucket.push(item);
      } else {
        map.set(label, [item]);
      }
    }
    return Array.from(map.entries()).map(([label, entries]) => ({ label, entries }));
  });

  function openEntry(item: HistoryItemView) {
    libraryCache.setMangaPreview({
      id: item.mangaId,
      title: item.title,
      coverToken: item.coverToken,
      site: item.site,
      isCompleted: item.isCompleted,
      unreadCount: item.unreadCount,
      bookmarked: item.bookmarked,
    });
    if (
      isTachibkCatalogSite(item.site) ||
      isMetadataOnlyChapterUrl(item.chapterUrl) ||
      (item.isCompleted && !item.hasNew)
    ) {
      router.goManga(item.mangaId);
      return;
    }
    router.goReader(item.mangaId, item.chapterUrl, item.scrollRatio, item.pageIndex);
  }

  async function removeOne(item: HistoryItemView) {
    try {
      await api.removeHistory(item.mangaId);
      libraryCache.removeHistoryItem(item.mangaId);
      toasts.push(t.toastRemovedHistory, "info", 1800);
    } catch {
    }
  }
</script>

<div
  class="flex flex-col gap-4 pt-1"
  style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
>
  <h1 class="page-title">History</h1>

  {#if loading}
    <div class="flex flex-col gap-4">
      <div class="card-surface overflow-hidden">
        {#each Array.from({ length: 3 }) as _, i (i)}
          <div class="px-4 py-4" style={i > 0 ? "border-top: 1px solid var(--divider);" : ""}>
            <div class="h-4 w-3/5 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
            <div class="mt-2 h-3 w-2/5 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
          </div>
        {/each}
      </div>
    </div>
  {:else if grouped.length === 0}
    <EmptyStateCard message="Let's read something!" />
  {:else}
    <div class="list-contain list-fade-mask flex flex-col gap-4 pb-10">
      {#each grouped as group (group.label)}
        <section class="flex flex-col gap-2">
          <h2 class="px-0.5 text-[13px] font-semibold" style="color: var(--text-muted);">
            {group.label}
          </h2>
          <div class="card-surface overflow-hidden">
            {#each group.entries as item, idx (item.mangaId)}
              {#if idx > 0}
                <div class="mx-4 h-px" style="background-color: var(--divider);"></div>
              {/if}
              <div class="flex min-h-[60px] items-center gap-2 px-4 py-3">
                <button
                  type="button"
                  use:pressable
                  onclick={() => openEntry(item)}
                  class="press-spring min-w-0 flex-1 text-left"
                >
                  <div class="truncate text-[14px] font-bold" style="color: var(--text);">
                    {item.title}
                  </div>
                  <div class="mt-0.5 flex items-center gap-2 text-[12px]" style="color: var(--text-muted);">
                    <span class="truncate">{item.chapterName}</span>
                    <span class="shrink-0 tabular-nums" style="color: var(--text-subtle);">
                      {formatTime(item.readAt)}
                    </span>
                  </div>
                </button>
                <button
                  type="button"
                  use:pressable
                  onclick={() => void removeOne(item)}
                  aria-label={t.removeHistoryTooltip}
                  class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-full"
                  style="color: var(--text-muted);"
                >
                  <X size={15} />
                </button>
              </div>
            {/each}
          </div>
        </section>
      {/each}
    </div>
  {/if}
</div>
