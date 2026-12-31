<script lang="ts">
  import {
    AlertTriangle,
    BookOpen,
    Compass,
    ExternalLink,
    Globe,
    Search,
    X,
  } from "lucide-svelte";
  import { onDestroy, onMount } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../lib/api";
  import { readClipboardTextSafe } from "../lib/clipboardPaste";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import { pressable, viewReveal } from "../lib/motion";
  import { formatSiteLabel } from "../lib/siteLabel";
  import { fetchFailureStore } from "../lib/stores/fetchFailure.svelte";
  import { heroTransitionStore } from "../lib/stores/heroTransition.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import { sanitizeTagList } from "../lib/tagSanitizer";
  import type {
    CatalogEntryView,
    SavedSourceView,
    SourceSearchGroupView,
  } from "../lib/types";
  import { classifyUrlInput, extractSharedUrl, isLikelyDirectContentUrl } from "../lib/urlInput";

  interface LocalMatchItem {
    mangaId: number;
    title: string;
    coverToken: string | null;
    site: string;
    latestChapterName: string | null;
    bookmarked: boolean;
    isCompleted: boolean;
    unreadCount: number;
  }

  let queryInput = $state("");
  let inputEl = $state<HTMLInputElement | null>(null);
  let loading = $state(false);
  let pasting = $state(false);
  let isComposing = false;

  let searchingSources = $state(false);
  let sourceSearchQuery = $state("");
  let sourceSearchScope = $state<number | "all">("all");
  let sourceSearchDone = $state(0);
  let sourceSearchTotal = $state(0);
  let sourceGroups = $state<SourceSearchGroupView[]>([]);
  let selectedSourceId = $state<number | null>(null);
  let openingEntryUrl = $state<string | null>(null);
  let failedIcons = $state<Record<number, boolean>>({});
  let failedResultCovers = $state<Record<string, boolean>>({});

  let isDestroyed = false;
  let submitSeq = 0;
  let entryOpenSeq = 0;
  let suggestDebounceTimer: number | null = null;
  let lastRouteSeq = -1;

  const t = $derived(settingsStore.t);
  const trimmedQuery = $derived(queryInput.trim());
  const hasInput = $derived(trimmedQuery.length > 0);
  const inputKind = $derived(trimmedQuery ? classifyUrlInput(trimmedQuery).kind : "empty");

  const savedSources = $derived(
    (libraryCache.sourcesByScope["main_only"] ?? []).filter((s) => s.isEnabled)
  );

  function normalizeSearchText(raw: string): string {
    return raw
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/[đĐ]/g, "d")
      .toLowerCase();
  }

  const localLibraryItems = $derived.by<LocalMatchItem[]>(() => {
    const byId = new Map<number, LocalMatchItem>();
    for (const h of libraryCache.history) {
      byId.set(h.mangaId, {
        mangaId: h.mangaId,
        title: h.title,
        coverToken: h.coverToken,
        site: h.site,
        latestChapterName: h.latestChapterName ?? h.chapterName ?? null,
        bookmarked: h.bookmarked,
        isCompleted: h.isCompleted,
        unreadCount: h.unreadCount,
      });
    }
    for (const b of libraryCache.bookmarksBySort["newest"] ?? []) {
      const existing = byId.get(b.mangaId);
      if (existing) {
        existing.bookmarked = true;
      } else {
        byId.set(b.mangaId, {
          mangaId: b.mangaId,
          title: b.title,
          coverToken: b.coverToken,
          site: b.site,
          latestChapterName: b.latestChapterName ?? b.chapterName ?? null,
          bookmarked: true,
          isCompleted: b.isCompleted,
          unreadCount: b.unreadCount,
        });
      }
    }
    return Array.from(byId.values());
  });

  const localMatches = $derived.by(() => {
    if (!trimmedQuery || inputKind === "direct_link") return [] as LocalMatchItem[];
    const needle = normalizeSearchText(trimmedQuery);
    return localLibraryItems
      .filter((item) => {
        const siteLabel = normalizeSearchText(formatSiteLabel(item.site));
        return (
          normalizeSearchText(item.title).includes(needle) ||
          siteLabel.includes(needle) ||
          (item.latestChapterName
            ? normalizeSearchText(item.latestChapterName).includes(needle)
            : false)
        );
      })
      .slice(0, 12);
  });

  const visibleGroups = $derived.by(() => {
    if (selectedSourceId === null) return sourceGroups;
    return sourceGroups.filter((g) => g.source.id === selectedSourceId);
  });

  const hitGroups = $derived(visibleGroups.filter((g) => g.entries.length > 0));
  const errorGroups = $derived(
    visibleGroups.filter((g) => g.entries.length === 0 && Boolean(g.error))
  );
  const totalSourceHits = $derived(
    hitGroups.reduce((sum, group) => sum + group.entries.length, 0)
  );
  const hasSearchedCurrentTarget = $derived(
    sourceSearchQuery === trimmedQuery &&
      (sourceSearchScope === "all" || sourceSearchScope === selectedSourceId)
  );

  async function ensureSourcesLoaded() {
    try {
      const list = await api.listSavedSources("main_only");
      if (!isDestroyed) libraryCache.setSources("main_only", list);
    } catch {
    }
  }

  onMount(() => {
    lastRouteSeq = router.transitionSeq;
    if (!libraryCache.historyLoaded) {
      void api
        .listHistory()
        .then((items) => {
          if (!isDestroyed) libraryCache.setHistory(items);
        })
        .catch(() => {});
    }
    if (!libraryCache.bookmarksLoaded["newest"]) {
      void api
        .listBookmarks("newest")
        .then((items) => {
          if (!isDestroyed) libraryCache.setBookmarks("newest", items);
        })
        .catch(() => {});
    }
    void ensureSourcesLoaded();
  });

  $effect(() => {
    const seq = router.transitionSeq;
    if (router.current.name !== "search") {
      if (inputEl && document.activeElement === inputEl) {
        inputEl.blur();
      }
      return;
    }
    if (seq !== lastRouteSeq || !libraryCache.sourcesLoaded["main_only"]) {
      lastRouteSeq = seq;
      void ensureSourcesLoaded();
    }
  });

  $effect(() => {
    if (selectedSourceId === null) return;
    if (!savedSources.some((s) => s.id === selectedSourceId)) {
      selectedSourceId = null;
    }
  });

  function isCancelledError(err: unknown): boolean {
    if (typeof err === "object" && err !== null && "kind" in err) {
      const k = (err as { kind?: unknown }).kind;
      return typeof k === "string" && k.trim().toLowerCase() === "cancelled";
    }
    return false;
  }

  function resetSourceSearch() {
    searchingSources = false;
    sourceSearchQuery = "";
    sourceSearchScope = "all";
    sourceSearchDone = 0;
    sourceSearchTotal = 0;
    sourceGroups = [];
  }

  function clearSuggestDebounce() {
    if (suggestDebounceTimer !== null) {
      window.clearTimeout(suggestDebounceTimer);
      suggestDebounceTimer = null;
    }
  }

  function cancelActiveWork(notifyBackend = true) {
    clearSuggestDebounce();
    submitSeq += 1;
    loading = false;
    if (searchingSources) {
      searchingSources = false;
      if (notifyBackend) {
        void api.cancelSavedSourcesSearch("main_only").catch(() => {});
      }
    }
  }

  onDestroy(() => {
    isDestroyed = true;
    clearSuggestDebounce();
    if (loading || searchingSources) {
      cancelActiveWork();
    }
  });

  function mergeStreamGroup(
    existing: SourceSearchGroupView[],
    incoming: SourceSearchGroupView
  ): SourceSearchGroupView[] {
    const next = existing.filter((g) => g.source.id !== incoming.source.id);
    next.push(incoming);
    return next.sort((a, b) => {
      const aHas = a.entries.length > 0 ? 1 : 0;
      const bHas = b.entries.length > 0 ? 1 : 0;
      if (bHas !== aHas) return bHas - aHas;
      return b.entries.length - a.entries.length;
    });
  }

  async function runSearchOrResolve(raw?: string, blurKeyboard = false) {
    const target = (raw ?? queryInput).trim();
    if (!target) {
      cancelActiveWork();
      resetSourceSearch();
      return;
    }

    if (blurKeyboard && document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }

    const classified = classifyUrlInput(target);
    if (classified.kind === "direct_link") {
      await resolveDirectUrl(classified.url, target, true);
      return;
    }

    if (
      searchingSources &&
      sourceSearchQuery === target &&
      sourceSearchScope === (selectedSourceId ?? "all")
    ) {
      return;
    }

    await runSavedSourceSearch(target, selectedSourceId);
  }

  function isCatalogPageError(err: unknown): boolean {
    if (typeof err === "object" && err !== null && "message" in err) {
      const m = (err as { message?: unknown }).message;
      return typeof m === "string" && m.includes("CATALOG_PAGE:");
    }
    return typeof err === "string" && err.includes("CATALOG_PAGE:");
  }

  async function resolveDirectUrl(directUrl: string, rawTarget: string, explicitRetry = false) {
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    cancelActiveWork();
    resetSourceSearch();
    const seq = ++submitSeq;
    loading = true;

    if (explicitRetry) {
      fetchFailureStore.clearCancelled(directUrl);
    }

    const openedWebView = await fetchFailureStore.maybeOpenInWebViewMode(directUrl, {
      onTryNormalMode: (finalUrl) => {
        void resolveDirectUrl(finalUrl, finalUrl, true);
      },
    });
    if (isDestroyed || seq !== submitSeq) return;
    if (openedWebView) {
      loading = false;
      return;
    }

    if (!isLikelyDirectContentUrl(directUrl)) {
      loading = false;
      router.goBrowse(directUrl);
      return;
    }

    try {
      await api.notifyNetworkChanged().catch(() => {});
      if (isDestroyed || seq !== submitSeq) return;
      const res = await api.importMangaFromUrl(directUrl);
      if (isDestroyed || seq !== submitSeq) return;

      fetchFailureStore.clearChallengeAttempt(directUrl);
      libraryCache.setMangaDetail(res.manga);
      router.goManga(res.manga.id);
    } catch (err) {
      if (isDestroyed || seq !== submitSeq) return;
      if (isCatalogPageError(err)) {
        router.goBrowse(directUrl);
        return;
      }
      if (!isCancelledError(err)) {
        const handled = fetchFailureStore.handleFetchError(
          err,
          directUrl,
          () => {
            void resolveDirectUrl(directUrl, rawTarget, true);
          },
          { explicitRetry }
        );
        if (!handled) {
          toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3800);
        }
      }
    } finally {
      if (!isDestroyed && seq === submitSeq) {
        loading = false;
      }
    }
  }

  async function runSavedSourceSearch(keyword: string, sourceId: number | null) {
    cancelActiveWork(sourceId !== null);
    const seq = ++submitSeq;

    if (!libraryCache.sourcesLoaded["main_only"]) {
      await ensureSourcesLoaded();
      if (isDestroyed || seq !== submitSeq) return;
    }

    const activeSources = savedSources;
    if (activeSources.length === 0) {
      sourceSearchQuery = keyword;
      sourceSearchScope = sourceId ?? "all";
      sourceSearchDone = 0;
      sourceSearchTotal = 0;
      sourceGroups = [];
      searchingSources = false;
      return;
    }

    searchingSources = true;
    sourceSearchQuery = keyword;
    sourceSearchScope = sourceId ?? "all";
    sourceSearchDone = 0;
    sourceSearchTotal = sourceId !== null ? 1 : activeSources.length;
    sourceGroups = [];
    failedResultCovers = {};

    if (sourceId !== null) {
      const targetSource = activeSources.find((s) => s.id === sourceId);
      if (!targetSource) {
        searchingSources = false;
        return;
      }
      try {
        const cat = await api.browseSavedSource(targetSource.id, keyword, 1, null, false);
        if (isDestroyed || seq !== submitSeq) return;
        sourceSearchDone = 1;
        sourceGroups = [
          {
            source: targetSource,
            entries: cat.entries,
            error: null,
          },
        ];
      } catch (err) {
        if (isDestroyed || seq !== submitSeq) return;
        sourceSearchDone = 1;
        if (!isCancelledError(err)) {
          sourceGroups = [
            {
              source: targetSource,
              entries: [],
              error: formatAppError(err, settingsStore.value.language).detail,
            },
          ];
        }
      } finally {
        if (!isDestroyed && seq === submitSeq) {
          searchingSources = false;
        }
      }
      return;
    }

    try {
      const finalRes = await api.searchSavedSourcesStream(keyword, "main_only", (ev) => {
        if (isDestroyed || seq !== submitSeq) return;
        if (ev.event === "started") {
          sourceSearchDone = 0;
          sourceSearchTotal = ev.total;
        } else if (ev.event === "group") {
          sourceSearchDone = ev.done;
          sourceSearchTotal = ev.total;
          sourceGroups = mergeStreamGroup(sourceGroups, ev.group);
        } else if (ev.event === "finished") {
          sourceSearchDone = ev.total;
          sourceSearchTotal = ev.total;
        }
      });
      if (isDestroyed || seq !== submitSeq) return;
      if (finalRes?.groups) {
        sourceGroups = finalRes.groups;
      }
    } catch (err) {
      if (isDestroyed || seq !== submitSeq) return;
      if (!isCancelledError(err)) {
        toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3400);
      }
    } finally {
      if (!isDestroyed && seq === submitSeq) {
        searchingSources = false;
      }
    }
  }

  function scheduleDebouncedSearch(raw: string) {
    clearSuggestDebounce();
    const trimmed = raw.trim();
    if (trimmed.length < 2) return;
    const classified = classifyUrlInput(trimmed);
    if (classified.kind === "direct_link") return;
    suggestDebounceTimer = window.setTimeout(() => {
      suggestDebounceTimer = null;
      if (isDestroyed || isComposing || queryInput.trim() !== trimmed) return;
      void runSavedSourceSearch(trimmed, selectedSourceId);
    }, 650);
  }

  function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    void runSearchOrResolve(queryInput, true);
  }

  function handleInput() {
    const trimmed = queryInput.trim();
    clearSuggestDebounce();
    if (trimmed.length === 0) {
      cancelActiveWork();
      resetSourceSearch();
      return;
    }
    if (!isComposing) {
      scheduleDebouncedSearch(trimmed);
    }
  }

  function handleCompositionStart() {
    isComposing = true;
    clearSuggestDebounce();
  }

  function handleCompositionEnd() {
    isComposing = false;
    scheduleDebouncedSearch(queryInput);
  }

  function handleNativePaste(e: ClipboardEvent) {
    const pasted = e.clipboardData?.getData("text")?.trim() ?? "";
    if (!pasted) return;
    const candidate = extractSharedUrl(pasted) ?? pasted;
    if (classifyUrlInput(candidate).kind === "direct_link") {
      e.preventDefault();
      queryInput = candidate;
      void runSearchOrResolve(candidate, true);
    }
  }

  function clearInput() {
    cancelActiveWork();
    queryInput = "";
    resetSourceSearch();
    inputEl?.focus();
  }

  function selectSourceChip(sourceId: number | null) {
    if (selectedSourceId === sourceId) return;
    selectedSourceId = sourceId;
    if (!trimmedQuery || inputKind === "direct_link") return;
    const alreadyCoveredByAll =
      sourceSearchQuery === trimmedQuery &&
      sourceSearchScope === "all" &&
      !searchingSources &&
      (sourceId === null || sourceGroups.some((g) => g.source.id === sourceId && !g.error));
    if (alreadyCoveredByAll) return;
    void runSavedSourceSearch(trimmedQuery, sourceId);
  }

  async function pasteFromClipboard() {
    if (pasting) return;
    pasting = true;
    try {
      const res = await readClipboardTextSafe();
      if (res.ok) {
        const next = extractSharedUrl(res.text) ?? res.text;
        queryInput = next;
        void runSearchOrResolve(next, true);
        return;
      }
      if (res.reason === "permission") {
        toasts.push(t.clipboardPermissionError, "info", 3200);
      } else if (res.reason === "empty") {
        toasts.push(t.clipboardEmptyError, "info", 2400);
      } else {
        toasts.push(t.clipboardUnsupportedError, "info", 2800);
      }
      inputEl?.focus();
    } finally {
      pasting = false;
    }
  }

  function openLocalMatch(item: LocalMatchItem) {
    libraryCache.setMangaPreview({
      id: item.mangaId,
      title: item.title,
      coverToken: item.coverToken,
      site: item.site,
      isCompleted: item.isCompleted,
      unreadCount: item.unreadCount,
      bookmarked: item.bookmarked,
    });
    router.goManga(item.mangaId);
  }

  async function openCatalogEntry(
    entry: CatalogEntryView,
    source: SavedSourceView,
    triggerEl?: HTMLElement | null
  ) {
    if (openingEntryUrl) return;
    const openSeq = ++entryOpenSeq;
    const coverEl = triggerEl?.querySelector<HTMLElement>("[data-hero-cover-src]") ?? null;
    openingEntryUrl = entry.url;
    try {
      const openedWebView = await fetchFailureStore.maybeOpenInWebViewMode(entry.url, {
        onTryNormalMode: () => {
          void openCatalogEntry(entry, source, triggerEl);
        },
      });
      if (openedWebView || isDestroyed || openSeq !== entryOpenSeq) return;

      const localHit = await api.findLibraryMangaByUrl(entry.url).catch(() => null);
      if (isDestroyed || openSeq !== entryOpenSeq) return;
      if (localHit) {
        libraryCache.setMangaDetail(localHit);
        heroTransitionStore.captureFromElement(
          coverEl,
          localHit.coverToken ?? entry.coverToken,
          localHit.id
        );
        router.goManga(localHit.id);
        return;
      }

      const tempId = libraryCache.registerPendingManga({
        url: entry.url,
        title: entry.title,
        coverToken: entry.coverToken,
        site: source.displayName,
        genres: entry.genres,
        status: entry.status,
        latestChapter: entry.latestChapter,
      });
      heroTransitionStore.captureFromElement(coverEl, entry.coverToken, tempId);
      router.goManga(tempId);
    } finally {
      if (!isDestroyed && openSeq === entryOpenSeq) {
        openingEntryUrl = null;
      }
    }
  }
</script><div
  class="flex flex-col gap-3.5 pt-1 pb-8"
  style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
>
  <h1 class="page-title">{t.sourcesSearchBtn}</h1>

  <form
    onsubmit={handleSubmit}
    class="url-input-surface flex h-[50px] items-center gap-1.5 rounded-[16px] pl-3.5 pr-1.5"
  >
    <Search size={17} strokeWidth={2} class="shrink-0" style="color: var(--text-muted);" />

    <input
      bind:this={inputEl}
      type="search"
      inputmode="search"
      enterkeyhint="search"
      bind:value={queryInput}
      oninput={handleInput}
      oncompositionstart={handleCompositionStart}
      oncompositionend={handleCompositionEnd}
      onpaste={handleNativePaste}
      placeholder={t.sourcesSearchPlaceholder}
      autocomplete="off"
      autocapitalize="off"
      spellcheck={false}
      aria-label={t.sourcesSearchPlaceholder}
      class="min-w-0 flex-1 truncate bg-transparent text-[13.5px] font-medium tracking-[-0.01em] outline-none placeholder:text-[var(--text-subtle)]"
      style="color: var(--text);"
    />

    {#if hasInput}
      <button
        type="button"
        use:pressable
        onclick={clearInput}
        aria-label={t.cancel}
        class="press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-full"
        style="color: var(--text-muted);"
      >
        <X size={17} strokeWidth={2.1} />
      </button>
    {/if}

    {#if hasInput}
      <button
        type="submit"
        use:pressable
        disabled={loading}
        aria-label={t.sourcesSearchBtn}
        class="btn-primary press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-[11px] disabled:opacity-60"
      >
        {#if loading || searchingSources}
          <LatticeLoader size="xs" tone="inherit" />
        {:else}
          <Search size={16} strokeWidth={2.2} />
        {/if}
      </button>
    {:else}
      <button
        type="button"
        use:pressable
        disabled={pasting}
        onclick={() => void pasteFromClipboard()}
        aria-label="Paste URL"
        class="press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-[11px] border disabled:opacity-60"
        style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
      >
        {#if loading}
          <LatticeLoader size="xs" />
        {:else}
          <svg
            width="18"
            height="18"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.85"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <rect x="8.5" y="2.5" width="7" height="3" rx="1.2" />
            <path
              d="M15.5 4H18a2 2 0 0 1 2 2v13.5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2.5"
            />
            <line x1="8" y1="10" x2="16" y2="10" />
            <line x1="8" y1="13.5" x2="16" y2="13.5" />
            <line x1="8" y1="17" x2="16" y2="17" />
          </svg>
        {/if}
      </button>
    {/if}
  </form>

  {#if savedSources.length > 0 && inputKind !== "direct_link"}
    <div class="reader-no-scrollbar -mx-1 flex items-center gap-1.5 overflow-x-auto px-1 py-0.5">
      <button
        type="button"
        use:pressable
        aria-pressed={selectedSourceId === null}
        onclick={() => selectSourceChip(null)}
        class="press-spring inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full border px-3 text-[12px] font-semibold"
        style={selectedSourceId === null
          ? "background-color: var(--primary-fill); border-color: var(--primary-fill); color: var(--primary-fg);"
          : "background-color: var(--surface-inset); border-color: var(--border); color: var(--text-muted);"}
      >
        <Globe size={12} />
        <span>{t.mangaLangAll} ({savedSources.length})</span>
      </button>

      {#each savedSources as src (src.id)}
        {@const active = selectedSourceId === src.id}
        <button
          type="button"
          use:pressable
          aria-pressed={active}
          onclick={() => selectSourceChip(src.id)}
          class="press-spring inline-flex h-8 max-w-[160px] shrink-0 items-center gap-1.5 rounded-full border px-2.5 text-[12px] font-semibold"
          style={active
            ? "background-color: var(--primary-fill); border-color: var(--primary-fill); color: var(--primary-fg);"
            : "background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"}
        >
          {#if src.iconToken && !failedIcons[src.id]}
            <img
              src={imgProxyUrl(src.iconToken)}
              alt=""
              loading="lazy"
              decoding="async"
              onerror={() => {
                failedIcons = { ...failedIcons, [src.id]: true };
              }}
              class="h-3.5 w-3.5 shrink-0 rounded-full object-cover"
            />
          {:else}
            <Globe size={12} class="shrink-0 opacity-75" />
          {/if}
          <span class="truncate">{src.displayName}</span>
        </button>
      {/each}
    </div>
  {/if}

  {#if hasInput && inputKind !== "direct_link"}
    {#if localMatches.length > 0}
      <section class="flex flex-col gap-2">
        <div class="section-heading px-1 text-[12px] font-bold tracking-wide uppercase">
          {t.navHome} ({localMatches.length})
        </div>
        <div class="card-surface overflow-hidden">
          {#each localMatches as item, idx (item.mangaId)}
            {#if idx > 0}
              <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>
            {/if}
            <button
              type="button"
              use:pressable
              onclick={() => openLocalMatch(item)}
              class="press-spring flex min-h-[60px] w-full items-center gap-3 px-3.5 py-2.5 text-left"
            >
              <div
                class="flex h-12 w-9 shrink-0 items-center justify-center overflow-hidden rounded-[8px]"
                style="background-color: var(--surface-inset); color: var(--text-muted);"
              >
                {#if item.coverToken && !failedResultCovers[`local:${item.mangaId}`]}
                  <img
                    src={imgProxyUrl(item.coverToken)}
                    alt=""
                    loading="lazy"
                    decoding="async"
                    onerror={() => {
                      failedResultCovers = { ...failedResultCovers, [`local:${item.mangaId}`]: true };
                    }}
                    class="h-full w-full object-cover"
                  />
                {:else}
                  <BookOpen size={14} />
                {/if}
              </div>
              <div class="min-w-0 flex-1">
                <div class="truncate text-[14px] font-bold" style="color: var(--text);">
                  {item.title}
                </div>
                <div class="truncate text-[11.5px]" style="color: var(--text-muted);">
                  {formatSiteLabel(item.site)}{item.latestChapterName ? ` · ${item.latestChapterName}` : ""}
                </div>
              </div>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    {#if savedSources.length === 0 && libraryCache.sourcesLoaded["main_only"]}
      <div class="card-surface flex flex-col items-center gap-3 px-4 py-6 text-center">
        <p class="text-[13.5px] font-semibold" style="color: var(--text-muted);">
          {t.sourcesEmptyTitle}
        </p>
        <button
          type="button"
          use:pressable
          onclick={() => router.goSources()}
          class="btn-primary press-spring inline-flex h-9 items-center gap-1.5 rounded-[12px] px-4 text-[12.5px] font-semibold"
        >
          <Compass size={14} />
          <span>{t.navSources}</span>
        </button>
      </div>
    {:else if searchingSources}
      <div class="card-surface flex items-center justify-between gap-3 px-4 py-3">
        <LatticeLoader
          size="xs"
          label={sourceSearchTotal > 0
            ? `${t.sourcesSearchBtn}... (${t.sourcesSearchProgress(sourceSearchDone, sourceSearchTotal)})`
            : `${t.sourcesSearchBtn}...`}
          inline
        />
        <button
          type="button"
          use:pressable
          onclick={() => cancelActiveWork(true)}
          class="btn-secondary press-spring h-8 rounded-[10px] px-3 text-[12px]"
        >
          {t.cancel}
        </button>
      </div>
    {:else if !hasSearchedCurrentTarget}
      <button
        type="button"
        use:pressable
        onclick={() => void runSavedSourceSearch(trimmedQuery, selectedSourceId)}
        class="card-surface press-spring flex min-h-[50px] w-full items-center justify-between gap-3 px-4 py-3 text-left"
      >
        <span class="flex min-w-0 items-center gap-2.5">
          <Compass size={16} class="shrink-0" style="color: var(--text-muted);" />
          <span class="truncate text-[13.5px] font-semibold" style="color: var(--text);">
            {t.sourcesSearchBtn} "{trimmedQuery}" · {t.navSources}
          </span>
        </span>
        <Search size={15} class="shrink-0" style="color: var(--text-muted);" />
      </button>
    {/if}

    {#if hitGroups.length > 0}
      <section in:viewReveal|local={{ duration: 170, y: 6 }} class="flex flex-col gap-3">
        <div class="section-heading px-1 text-[12px] font-bold tracking-wide uppercase">
          {t.sourcesResultsHeading(sourceSearchQuery || trimmedQuery, totalSourceHits)}
        </div>

        {#each hitGroups as group (group.source.id)}
          <div class="card-surface overflow-hidden">
            <div
              class="flex items-center justify-between gap-2 border-b px-3.5 py-2.5"
              style="border-color: var(--divider);"
            >
              <div class="flex min-w-0 items-center gap-2">
                <span class="flex h-6 w-6 shrink-0 items-center justify-center overflow-hidden rounded-full" style="background-color: var(--surface-inset);">
                  {#if group.source.iconToken && !failedIcons[group.source.id]}
                    <img
                      src={imgProxyUrl(group.source.iconToken)}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      onerror={() => {
                        failedIcons = { ...failedIcons, [group.source.id]: true };
                      }}
                      class="h-full w-full object-cover"
                    />
                  {:else}
                    <Globe size={13} style="color: var(--text-muted);" />
                  {/if}
                </span>
                <span class="truncate text-[13.5px] font-bold" style="color: var(--text);">
                  {group.source.displayName}
                </span>
                <span class="chip-neutral shrink-0 px-2 py-0.5 text-[11px] tabular-nums">
                  {group.entries.length}
                </span>
              </div>

              <button
                type="button"
                use:pressable
                onclick={() =>
                  router.goBrowse(group.source.baseUrl, undefined, false, group.source.id)}
                class="btn-secondary press-spring inline-flex h-7 shrink-0 items-center gap-1 rounded-[9px] px-2.5 text-[11.5px] font-semibold"
              >
                <ExternalLink size={11} />
                <span>{t.sourcesBrowseBtn}</span>
              </button>
            </div>

            {#each group.entries as entry, idx (entry.url)}
              {@const coverKey = `src:${group.source.id}:${entry.url}`}
              {@const entryTags = sanitizeTagList(entry.genres, group.source.displayName).slice(0, 2)}
              {#if idx > 0}
                <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>
              {/if}
              <button
                type="button"
                use:pressable
                disabled={openingEntryUrl === entry.url}
                onclick={(e) => void openCatalogEntry(entry, group.source, e.currentTarget)}
                class="press-spring flex min-h-[74px] w-full items-center gap-3 px-3.5 py-2.5 text-left disabled:opacity-60"
              >
                <div
                  data-hero-cover-src={entry.coverToken ? imgProxyUrl(entry.coverToken) : undefined}
                  class="flex h-14 w-10 shrink-0 items-center justify-center overflow-hidden rounded-[8px]"
                  style="background-color: var(--surface-inset); color: var(--text-muted);"
                >
                  {#if entry.coverToken && !failedResultCovers[coverKey]}
                    <img
                      src={imgProxyUrl(entry.coverToken)}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      onerror={() => {
                        failedResultCovers = { ...failedResultCovers, [coverKey]: true };
                      }}
                      class="h-full w-full object-cover"
                    />
                  {:else}
                    <BookOpen size={15} />
                  {/if}
                </div>

                <div class="min-w-0 flex-1">
                  <div class="line-clamp-2 text-[14px] font-bold leading-snug" style="color: var(--text);">
                    {entry.title}
                  </div>
                  <div class="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] font-medium" style="color: var(--text-muted);">
                    {#if entry.latestChapter}
                      <span class="truncate">{entry.latestChapter}</span>
                    {:else if entry.chapterCount}
                      <span class="tabular-nums">{t.chapterCount(entry.chapterCount)}</span>
                    {/if}
                    {#if entry.status}
                      <span>· {entry.status}</span>
                    {/if}
                  </div>
                  {#if entryTags.length > 0}
                    <div class="mt-1 flex flex-wrap gap-1">
                      {#each entryTags as tag (tag)}
                        <span
                          class="rounded-full px-2 py-0.5 text-[10px] font-semibold"
                          style="background-color: var(--surface-inset); color: var(--text-muted);"
                        >
                          {tag}
                        </span>
                      {/each}
                    </div>
                  {/if}
                </div>
              </button>
            {/each}
          </div>
        {/each}
      </section>
    {:else if hasSearchedCurrentTarget && !searchingSources && savedSources.length > 0 && localMatches.length === 0}
      <div class="card-surface px-4 py-6 text-center text-[13px] font-medium" style="color: var(--text-muted);">
        {t.sourcesSearchEmpty}
      </div>
    {/if}

    {#if errorGroups.length > 0 && !searchingSources}
      <div class="card-surface flex flex-col divide-y overflow-hidden" style="--tw-divide-opacity: 1; border-color: var(--divider);">
        {#each errorGroups as group (group.source.id)}
          <div class="flex items-center justify-between gap-2 px-3.5 py-2.5" style="border-color: var(--divider);">
            <div class="flex min-w-0 items-center gap-2 text-[12px]" style="color: var(--text-muted);">
              <AlertTriangle size={13} class="shrink-0" style="color: var(--red-text);" />
              <span class="truncate font-semibold" style="color: var(--text);">{group.source.displayName}</span>
              <span class="truncate">{group.error}</span>
            </div>
            <button
              type="button"
              use:pressable
              onclick={() =>
                router.goBrowse(group.source.baseUrl, undefined, false, group.source.id)}
              class="btn-secondary press-spring inline-flex h-7 shrink-0 items-center gap-1 rounded-[9px] px-2.5 text-[11px] font-semibold"
            >
              <ExternalLink size={11} />
              <span>{t.sourcesBrowseBtn}</span>
            </button>
          </div>
        {/each}
      </div>
    {/if}
  {/if}
</div>