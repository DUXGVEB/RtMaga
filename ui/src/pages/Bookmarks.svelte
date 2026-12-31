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
  import type {
    BookmarkItemView,
    BookmarkSort,
    LibrarySortField,
    SortDirection,
  } from "../lib/types";

  let sortField = $state<LibrarySortField>("added");
  let sortDir = $state<SortDirection>("desc");
  const backendSort = $derived<BookmarkSort>(sortField === "title" ? "title" : "newest");
  let loading = $state(!libraryCache.bookmarksLoaded["newest"]);

  const t = $derived(settingsStore.t);
  const rawItems = $derived(libraryCache.bookmarksBySort[backendSort] ?? []);

  const items = $derived.by(() => {
    const list = [...rawItems];
    const dir = sortDir === "asc" ? 1 : -1;
    list.sort((a, b) => {
      if (sortField === "title") {
        return a.title.localeCompare(b.title, undefined, { sensitivity: "base" });
      }
      return (a.bookmarkedAt - b.bookmarkedAt) * dir;
    });
    return list;
  });

  const sortOptions = $derived([
    { id: "added", label: "Date" },
    { id: "title", label: t.sortTitleName },
  ]);

  async function load(selectedSort: BookmarkSort, showSpinner = false) {
    if (showSpinner && !libraryCache.bookmarksLoaded[selectedSort]) {
      loading = true;
    }
    try {
      const list = await api.listBookmarks(selectedSort);
      libraryCache.setBookmarks(selectedSort, list);
    } catch {
    } finally {
      loading = false;
    }
  }

  let lastRefreshSeq = -1;

  onMount(() => {
    lastRefreshSeq = router.transitionSeq;
    void load(backendSort, !libraryCache.bookmarksLoaded[backendSort]);
  });

  $effect(() => {
    const seq = router.transitionSeq;
    const isBookmarks = router.current.name === "bookmarks";
    const sort = backendSort;
    const loaded = Boolean(libraryCache.bookmarksLoaded[sort]);
    if (!isBookmarks) return;
    if (seq !== lastRefreshSeq || !loaded) {
      lastRefreshSeq = seq;
      void load(sort, !loaded);
    }
  });

  $effect(() => {
    void updatesStore.lastFound;
    if (updatesStore.lastFound.length > 0) {
      void load(backendSort, false);
    }
  });

  function setPreview(item: BookmarkItemView) {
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
      bookmarked: true,
    });
  }

  function openMangaDetail(item: BookmarkItemView, coverEl: HTMLElement | null) {
    setPreview(item);
    if (item.coverToken) {
      heroTransitionStore.captureFromElement(coverEl, item.coverToken, item.mangaId);
    }
    router.goManga(item.mangaId);
  }

  function openMangaCover(item: BookmarkItemView, coverEl: HTMLElement | null) {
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
  <h1 class="page-title">{t.navBookmarks}</h1>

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
          </div>
        </div>
      {/each}
    </div>
  {:else if items.length === 0}
    <EmptyStateCard message="No bookmarks yet." />
  {:else}
    <SortBar
      variant="icon"
      prefix="Sort"
      options={sortOptions}
      value={sortField}
      direction={sortField === "title" ? undefined : sortDir}
      directionLabels={{ desc: t.newestFirst, asc: t.oldestFirst }}
      onSelect={(id) => {
        const nextField = id as LibrarySortField;
        sortField = nextField;
        const nextBackend: BookmarkSort = nextField === "title" ? "title" : "newest";
        void load(nextBackend, !libraryCache.bookmarksLoaded[nextBackend]);
      }}
      onToggleDirection={sortField === "title"
        ? undefined
        : (dir) => {
            sortDir = dir;
          }}
    />

    <div class="list-contain list-fade-mask grid grid-cols-2 gap-3 pb-10">
      {#each items as item, idx (item.mangaId)}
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
