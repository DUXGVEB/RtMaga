<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import EmptyStateCard from "../lib/components/EmptyStateCard.svelte";
  import MangaGridCard from "../lib/components/MangaGridCard.svelte";
  import SortBar from "../lib/components/SortBar.svelte";
  import { resolveCoverResumeTarget } from "../lib/mangaCardActions";
  import { heroTransitionStore } from "../lib/stores/heroTransition.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { updatesStore } from "../lib/stores/updates.svelte";
  import type { HistoryItemView, LibrarySortField, SortDirection } from "../lib/types";

  let loading = $state(!libraryCache.historyLoaded);
  let sortField = $state<LibrarySortField>("added");
  let sortDir = $state<SortDirection>("desc");

  const t = $derived(settingsStore.t);
  const items = $derived(libraryCache.history);

  function compareItems(a: HistoryItemView, b: HistoryItemView): number {
    if (sortField === "title") {
      return a.title.localeCompare(b.title, undefined, { sensitivity: "base" });
    }
    const dir = sortDir === "asc" ? 1 : -1;
    return (a.readAt - b.readAt) * dir;
  }

  const sortedItems = $derived([...items].sort(compareItems));

  const sortOptions = $derived([
    { id: "added", label: "Date" },
    { id: "title", label: t.sortTitleName },
  ]);

  let retryTimer: ReturnType<typeof setTimeout> | null = null;

  async function load(showSpinner = false, attempt = 0) {
    if (showSpinner && !libraryCache.historyLoaded) {
      loading = true;
    }
    try {
      const list = await api.listHistory();
      if (retryTimer !== null) {
        clearTimeout(retryTimer);
        retryTimer = null;
      }
      libraryCache.setHistory(list);
      updatesStore.setNewCountFromHistory(list.filter((it) => it.hasNew).length);
      loading = false;
    } catch {
      if (!libraryCache.historyLoaded && attempt < 4) {
        const delayMs = 300 * (attempt + 1);
        if (retryTimer !== null) clearTimeout(retryTimer);
        retryTimer = setTimeout(() => {
          retryTimer = null;
          void load(showSpinner, attempt + 1);
        }, delayMs);
        return;
      }
      loading = false;
    }
  }

  let lastRefreshSeq = -1;

  onMount(() => {
    lastRefreshSeq = router.transitionSeq;
    void load(!libraryCache.historyLoaded);
    return () => {
      if (retryTimer !== null) {
        clearTimeout(retryTimer);
        retryTimer = null;
      }
    };
  });

  $effect(() => {
    const seq = router.transitionSeq;
    const isHome = router.current.name === "home";
    const loaded = libraryCache.historyLoaded;
    if (!isHome) return;
    if (seq !== lastRefreshSeq || !loaded) {
      lastRefreshSeq = seq;
      void load(!loaded);
    }
  });

  $effect(() => {
    void updatesStore.lastFound;
    if (updatesStore.lastFound.length > 0) {
      void load(false);
    }
  });

  function setPreview(item: HistoryItemView) {
    libraryCache.setMangaPreview({
      id: item.mangaId,
      title: item.title,
      coverToken: item.coverToken,
      coverPending: libraryCache.isCoverLoaderActive(
        item.mangaId,
        item.coverPending,
        item.coverToken
      ),
      site: item.site,
      isCompleted: item.isCompleted,
      unreadCount: item.unreadCount,
      bookmarked: item.bookmarked,
    });
  }

  function openMangaDetail(item: HistoryItemView, coverEl: HTMLElement | null) {
    setPreview(item);
    if (item.coverToken) {
      heroTransitionStore.captureFromElement(coverEl, item.coverToken, item.mangaId);
    }
    router.goManga(item.mangaId);
  }

  function openMangaCover(item: HistoryItemView, coverEl: HTMLElement | null) {
    const target = resolveCoverResumeTarget(item);
    if (target.kind === "detail") {
      openMangaDetail(item, coverEl);
      return;
    }
    setPreview(item);
    router.goReader(target.mangaId, target.chapterUrl, target.scrollRatio, target.pageIndex);
  }
</script><div
  class="flex flex-col gap-3.5 pt-1"
  style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
>
  <SortBar
    variant="icon"
    prefix="Sort"
    options={sortOptions}
    value={sortField}
    direction={sortField === "title" ? undefined : sortDir}
    directionLabels={{ desc: t.newestFirst, asc: t.oldestFirst }}
    onSelect={(id) => {
      sortField = id as LibrarySortField;
    }}
    onToggleDirection={sortField === "title"
      ? undefined
      : (dir) => {
          sortDir = dir;
        }}
  />

  {#if loading}
    <div class="grid grid-cols-2 gap-3">
      {#each Array.from({ length: 6 }) as _, i (i)}
        <div class="card-surface overflow-hidden">
          <div
            class="aspect-[4/5] w-full animate-pulse"
            style="background-color: var(--surface-inset);"
          ></div>
          <div class="px-3 py-3">
            <div
              class="h-3.5 w-4/5 animate-pulse rounded"
              style="background-color: var(--surface-inset);"
            ></div>
            <div
              class="mt-1.5 h-3.5 w-3/5 animate-pulse rounded"
              style="background-color: var(--surface-inset);"
            ></div>
          </div>
        </div>
      {/each}
    </div>
  {:else if sortedItems.length === 0}
    <EmptyStateCard message={t.noRecentTitle} />
  {:else}
    <div class="list-contain list-fade-mask grid grid-cols-2 gap-3 pb-10">
      {#each sortedItems as item, idx (item.mangaId)}
        <MangaGridCard
          mangaId={item.mangaId}
          title={item.title}
          coverToken={item.coverToken}
          coverPending={libraryCache.isCoverLoaderActive(
            item.mangaId,
            item.coverPending,
            item.coverToken
          )}
          priority={idx < 4}
          onCoverClick={(coverEl) => openMangaCover(item, coverEl)}
          onTitleClick={(coverEl) => openMangaDetail(item, coverEl)}
        />
      {/each}
    </div>
  {/if}
</div>
