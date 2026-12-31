<script lang="ts">
  import { BookOpen, Check, ChevronDown, Dices, Play, Tag, X } from "lucide-svelte";
  import { untrack } from "svelte";
  import { api } from "../api";
  import {
    buildUnifiedLibraryItems,
    extractCachedMangaMeta,
    extractGenreStats,
    filterItemsByGenre,
    RANDOM_POOL_DEFAULT_BOUND,
    sampleBoundedPool,
    type RandomMangaItem,
  } from "../depthCarouselMath";
  import { localizeMangaStatus } from "../i18n";
  import { glassMenu, pressable } from "../motion";
  import { formatSiteLabel } from "../siteLabel";
  import { libraryCache } from "../stores/libraryCache.svelte";
  import { randomMangaStore, type RandomMangaScope } from "../stores/randomManga.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { sanitizeTagList } from "../tagSanitizer";
  import GlassSheet from "./GlassSheet.svelte";
  import StackDeck from "./StackDeck.svelte";

  const MAX_HYDRATE_ITEMS = 180;
  const HYDRATE_BATCH_SIZE = 6;

  const t = $derived(settingsStore.t);

  let scope = $state<RandomMangaScope>("all");
  let selectedGenre = $state<string>("__all__");
  let genreMenuOpen = $state(false);
  let poolIds = $state<number[]>([]);
  let activeIndex = $state(0);
  let isSpinning = $state(false);
  let deckRef = $state<{ spin: () => void } | null>(null);
  let hydrateVersion = 0;

  const bookmarksList = $derived(libraryCache.bookmarksBySort["newest"] ?? []);

  const allLibraryItems = $derived(
    buildUnifiedLibraryItems(
      libraryCache.history,
      bookmarksList,
      libraryCache.mangaMetaById,
      scope
    )
  );

  const itemById = $derived(new Map(allLibraryItems.map((it) => [it.id, it])));
  const genreStats = $derived(extractGenreStats(allLibraryItems));
  const filteredItems = $derived(filterItemsByGenre(allLibraryItems, selectedGenre));

  const poolItems = $derived(
    poolIds
      .map((id) => itemById.get(id))
      .filter((it): it is RandomMangaItem => it !== undefined)
  );

  const activeItem = $derived<RandomMangaItem | null>(
    poolItems[activeIndex] ?? poolItems[0] ?? null
  );

  const selectedGenreLabel = $derived.by(() => {
    if (selectedGenre === "__all__") {
      return `${t.randomMangaGenreAll} (${allLibraryItems.length})`;
    }
    const found = genreStats.find((g) => g.name === selectedGenre);
    return found ? `${found.name} (${found.count})` : selectedGenre;
  });

  const displayTags = $derived.by(() => {
    if (!activeItem) return { visible: [] as string[], overflow: 0 };
    const cleanGenres = sanitizeTagList(activeItem.genres, activeItem.site);
    const visible = cleanGenres.slice(0, 3);
    return { visible, overflow: Math.max(0, cleanGenres.length - 3) };
  });

  const displaySourceName = $derived(activeItem ? formatSiteLabel(activeItem.site) : "");
  const canRoll = $derived(poolItems.length > 1);

  const displayStatus = $derived.by(() => {
    if (!activeItem) return "";
    if (activeItem.status) return localizeMangaStatus(activeItem.status, t);
    if (activeItem.isCompleted) return t.badgeCompleted;
    return localizeMangaStatus("Ongoing", t);
  });

  function rebuildPool(
    avoidId: number | null = randomMangaStore.lastPickedId,
    sourceItems?: readonly RandomMangaItem[]
  ) {
    const candidates = sourceItems ?? filteredItems;
    const sampled = sampleBoundedPool(candidates, RANDOM_POOL_DEFAULT_BOUND, avoidId);
    poolIds = sampled.map((it) => it.id);
    activeIndex = 0;
  }

  async function ensureLibraryLoaded(version: number) {
    const needsHistory = untrack(() => !libraryCache.historyLoaded);
    const needsBookmarks = untrack(() => !libraryCache.bookmarksLoaded["newest"]);
    if (!needsHistory && !needsBookmarks) return;
    const [hist, bms] = await Promise.all([
      needsHistory ? api.listHistory().catch(() => null) : Promise.resolve(null),
      needsBookmarks ? api.listBookmarks("newest").catch(() => null) : Promise.resolve(null),
    ]);
    if (version !== hydrateVersion) return;
    if (hist) libraryCache.setHistory(hist);
    if (bms) libraryCache.setBookmarks("newest", bms);
    if (
      !isSpinning &&
      activeIndex === 0 &&
      poolIds.length < Math.min(filteredItems.length, RANDOM_POOL_DEFAULT_BOUND)
    ) {
      rebuildPool(untrack(() => randomMangaStore.lastPickedId));
    }
  }

  async function hydrateMeta(version: number) {
    const list = untrack(() => allLibraryItems.slice(0, MAX_HYDRATE_ITEMS));
    const metaById = untrack(() => libraryCache.mangaMetaById);
    const missing = list.map((it) => it.id).filter((id) => !metaById[id]);
    for (let i = 0; i < missing.length; i += HYDRATE_BATCH_SIZE) {
      if (version !== hydrateVersion || !randomMangaStore.isOpen) return;
      const batch = missing.slice(i, i + HYDRATE_BATCH_SIZE);
      const settled = await Promise.allSettled(batch.map((id) => api.getManga(id)));
      if (version !== hydrateVersion || !randomMangaStore.isOpen) return;
      const parsed = [];
      for (const res of settled) {
        if (res.status === "fulfilled" && res.value) {
          parsed.push(extractCachedMangaMeta(res.value));
        }
      }
      if (parsed.length > 0) libraryCache.setMangaMetaBatch(parsed);
      if (i + HYDRATE_BATCH_SIZE < missing.length) {
        await new Promise<void>((resolve) => window.setTimeout(resolve, 16));
      }
    }
  }

  $effect.pre(() => {
    const open = randomMangaStore.isOpen;
    const nextScope = randomMangaStore.scope;
    if (!open) {
      hydrateVersion += 1;
      genreMenuOpen = false;
      isSpinning = false;
      return;
    }
    untrack(() => {
      scope = nextScope;
      selectedGenre = "__all__";
      genreMenuOpen = false;
      const ver = ++hydrateVersion;
      const initialItems = buildUnifiedLibraryItems(
        libraryCache.history,
        libraryCache.bookmarksBySort["newest"] ?? [],
        libraryCache.mangaMetaById,
        nextScope
      );
      rebuildPool(randomMangaStore.lastPickedId, initialItems);
      void ensureLibraryLoaded(ver).then(() => hydrateMeta(ver));
    });
  });

  function selectGenre(genre: string) {
    selectedGenre = genre;
    genreMenuOpen = false;
    const filtered = filterItemsByGenre(allLibraryItems, genre);
    rebuildPool(null, filtered);
  }

  function handleRandomPick() {
    if (!canRoll || isSpinning) return;
    deckRef?.spin();
  }

  function seedPreview(item: RandomMangaItem) {
    libraryCache.setMangaPreview({
      id: item.id,
      title: item.title,
      coverToken: item.cover,
      site: item.site,
      isCompleted: item.isCompleted,
      unreadCount: item.unreadCount,
      bookmarked: item.bookmarked,
    });
    randomMangaStore.rememberPick(item.id);
  }

  function handleReadNow() {
    if (!activeItem) return;
    seedPreview(activeItem);
    randomMangaStore.close();
    if (activeItem.resumeChapterUrl && !(activeItem.isCompleted && !activeItem.hasNew)) {
      router.goReader(
        activeItem.id,
        activeItem.resumeChapterUrl,
        activeItem.resumeScrollRatio,
        activeItem.resumePageIndex
      );
      return;
    }
    router.goManga(activeItem.id);
  }

  function handleViewDetails() {
    if (!activeItem) return;
    seedPreview(activeItem);
    randomMangaStore.close();
    router.goManga(activeItem.id);
  }
</script><GlassSheet
  open={randomMangaStore.isOpen}
  onClose={() => randomMangaStore.close()}
  zIndex={65}
  maxHeight="92dvh"
>
  <div
    class="flex items-center justify-between gap-3 border-b px-4 pt-1 pb-3"
    style="border-color: var(--divider);"
  >
    <div class="flex items-center gap-2.5">
      <span class="icon-tile h-8 w-8 rounded-[10px]">
        <Dices size={16} strokeWidth={2} />
      </span>
      <h2 class="text-[16px] font-bold" style="color: var(--text);">{t.randomMangaTitle}</h2>
    </div>

    <button
      type="button"
      use:pressable
      onclick={() => randomMangaStore.close()}
      aria-label={t.cancel}
      class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
      style="background-color: var(--chip-bg); color: var(--text);"
    >
      <X size={16} />
    </button>
  </div>

  <div class="min-h-0 flex-1 overflow-y-auto px-4 pt-3 pb-2">
    <div class="relative z-40">
      <button
        type="button"
        use:pressable
        onclick={() => {
          genreMenuOpen = !genreMenuOpen;
        }}
        aria-expanded={genreMenuOpen}
        class="inset-field press-spring flex h-11 w-full items-center justify-between gap-2 px-3.5 text-[13.5px] font-medium"
      >
        <span class="flex min-w-0 items-center gap-2 truncate">
          <Tag size={15} strokeWidth={1.9} class="shrink-0" style="color: var(--text-muted);" />
          <span class="truncate" style="color: var(--text);">{selectedGenreLabel}</span>
        </span>
        <ChevronDown
          size={15}
          strokeWidth={2}
          class="chevron-rot shrink-0"
          data-open={genreMenuOpen}
          style="color: var(--text-muted);"
        />
      </button>

      {#if genreMenuOpen}
        <button
          type="button"
          data-no-sheet-drag
          aria-label={t.cancel}
          ontouchmove={(e) => e.preventDefault()}
          onclick={() => {
            genreMenuOpen = false;
          }}
          class="fixed inset-0 z-30 bg-transparent"
          style="touch-action: none;"
        ></button>

        <div
          data-no-sheet-drag
          transition:glassMenu|local={{ origin: "top center", duration: 210 }}
          class="glass-menu absolute top-full right-0 left-0 z-40 mt-1.5 max-h-60 overflow-y-auto rounded-[20px] py-1.5"
          style="overscroll-behavior: contain; touch-action: pan-y;"
        >
          <button
            type="button"
            onclick={() => selectGenre("__all__")}
            class="flex w-full items-center justify-between gap-2 px-4 py-2.5 text-left text-[13.5px]"
            style="color: var(--text); font-weight: {selectedGenre === '__all__' ? 700 : 500};"
          >
            <span>{t.randomMangaGenreAll} ({allLibraryItems.length})</span>
            {#if selectedGenre === "__all__"}
              <Check size={14} strokeWidth={2.4} />
            {/if}
          </button>

          {#each genreStats as g (g.name)}
            {@const active = selectedGenre === g.name}
            <button
              type="button"
              onclick={() => selectGenre(g.name)}
              class="flex w-full items-center justify-between gap-2 px-4 py-2.5 text-left text-[13.5px]"
              style="color: var(--text); font-weight: {active ? 700 : 500};"
            >
              <span class="truncate">{g.name} ({g.count})</span>
              {#if active}
                <Check size={14} strokeWidth={2.4} />
              {/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>

    {#if activeItem}
      <div class="relative z-0 mt-3 -mx-4">
        <StackDeck
          bind:this={deckRef}
          items={poolItems}
          onActiveChange={(idx) => {
            activeIndex = idx;
          }}
          onSpinningChange={(val) => {
            isSpinning = val;
          }}
          onPicked={(id) => {
            randomMangaStore.rememberPick(id);
          }}
        />
      </div>

      <div class="card-surface mt-3 flex flex-col rounded-[20px] p-3.5">
        <div class="flex h-6 items-center gap-1.5 overflow-hidden whitespace-nowrap">
          <span class="chip-neutral shrink-0 px-2.5 py-0.5">
            {t.randomMangaTitleCount(filteredItems.length)}
          </span>
          {#if displayStatus}
            <span class="chip-red-text shrink-0 px-2.5 py-0.5">{displayStatus}</span>
          {/if}
          {#if displaySourceName}
            <span class="chip-neutral min-w-0 max-w-[160px] truncate px-2.5 py-0.5">
              {displaySourceName}
            </span>
          {/if}
        </div>

        <h3 class="mt-2 line-clamp-2 h-[44px] text-[17px] font-bold leading-[22px]" style="color: var(--text);">
          {activeItem.title}
        </h3>

        <div class="mt-1 flex h-[18px] items-center gap-x-1.5 overflow-hidden whitespace-nowrap text-[12px] leading-[18px]">
          <span class="shrink-0 font-bold" style="color: var(--text);">{t.chapterCount(activeItem.chapters)}</span>
          <span class="shrink-0" style="color: var(--text-subtle);">•</span>
          <span class="shrink-0 font-bold" style="color: var(--text);">{t.randomMangaUnreadCount(activeItem.unreadCount)}</span>
          {#if activeItem.latestChapterName}
            <span class="shrink-0" style="color: var(--text-subtle);">•</span>
            <span class="min-w-0 truncate" style="color: var(--text-muted);">{activeItem.latestChapterName}</span>
          {/if}
        </div>

        <div class="mt-2 flex h-6 items-center gap-1.5 overflow-hidden whitespace-nowrap">
          {#each displayTags.visible as tag (tag)}
            <span class="chip-red-text shrink-0 px-2.5 py-0.5">{tag}</span>
          {/each}
          {#if displayTags.overflow > 0}
            <span class="chip-neutral shrink-0 px-2 py-0.5">+{displayTags.overflow}</span>
          {/if}
        </div>

        <p class="mt-2 line-clamp-2 h-[38px] text-[12px] leading-[19px]" style="color: var(--text-muted);">
          {activeItem.summary ?? ""}
        </p>
      </div>
    {:else}
      <div class="card-surface mt-4 flex min-h-[200px] items-center justify-center p-6 text-center">
        <p class="text-[14px] font-bold" style="color: var(--text-muted);">{t.noRecentTitle}</p>
      </div>
    {/if}
  </div>

  <div class="flex items-center gap-2.5 px-4 pt-2.5">
    <button
      type="button"
      use:pressable
      disabled={!canRoll || isSpinning}
      onclick={handleRandomPick}
      class="btn-primary press-spring h-12 min-w-0 flex-1 rounded-[16px] px-4 text-[14px] disabled:opacity-100"
      style={poolItems.length === 1
        ? "background-color: var(--surface-inset); color: var(--text-muted); border: 1px solid var(--border);"
        : !canRoll || isSpinning
          ? "opacity: 0.45;"
          : ""}
    >
      <Dices size={17} strokeWidth={2} />
      <span>
        {poolItems.length === 1
          ? t.randomMangaNeedMore
          : isSpinning
            ? t.randomMangaSpinningBtn
            : t.randomMangaSpinBtn}
      </span>
    </button>

    <div class="glass-surface flex h-12 shrink-0 items-center gap-1 rounded-[16px] px-1.5">
      <button
        type="button"
        use:pressable
        disabled={!activeItem || isSpinning}
        onclick={handleReadNow}
        aria-label={t.randomMangaReadNowBtn}
        class="press-spring flex h-9 w-9 items-center justify-center rounded-full disabled:opacity-40"
        style="color: var(--text);"
      >
        <Play size={16} fill="currentColor" strokeWidth={0} />
      </button>
      <button
        type="button"
        use:pressable
        disabled={!activeItem || isSpinning}
        onclick={handleViewDetails}
        aria-label={t.randomMangaViewDetailsBtn}
        class="press-spring flex h-9 w-9 items-center justify-center rounded-full disabled:opacity-40"
        style="color: var(--text);"
      >
        <BookOpen size={16} strokeWidth={1.9} />
      </button>
    </div>
  </div>
</GlassSheet>
