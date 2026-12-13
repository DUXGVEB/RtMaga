<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import {
    AlertTriangle,
    ArrowDown,
    ArrowLeftRight,
    BookOpen,
    Check,
    ChevronDown,
    Compass,
    Edit3,
    ExternalLink,
    Filter,
    Globe,
    Plus,
    Search,
    Trash2,
    X,
  } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { api, formatAppError, imgProxyUrl } from "../api";
  import {
    adaptiveOverlay,
    backdropFade,
    badgePop,
    collapseReveal,
    createOverlayGuard,
    flipDuration,
    itemExit,
    popoverPop,
    pressable,
    shouldStaggerItem,
    staggerDelay,
    viewReveal,
  } from "../motion";
  import { deviceEnv } from "../stores/deviceEnv.svelte";
  import { heroTransitionStore } from "../stores/heroTransition.svelte";
  import { libraryCache } from "../stores/libraryCache.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import {
    emptyFilterQuery,
    emptyFilterSchema,
    filterKeyFor,
    hasActiveFilters,
    mergeFilterSchemas,
    normalizeFilterQuery,
    resolveUnfilteredBaseUrl,
    webFilterStore,
  } from "../stores/webFilter.svelte";
  import { classifyUrlInput, isLikelyDirectContentUrl } from "../urlInput";
  import type {
    CatalogEntryView,
    CatalogFilterQuery,
    LibrarySortField,
    MultiSourceSearchResponse,
    SavedSourceView,
    SiteFilterSchema,
    SortDirection,
    SourceSearchGroupView,
  } from "../types";
  import ExtensionImportPanel from "./ExtensionImportPanel.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";
  import SquishSwitch from "./SquishSwitch.svelte";
  import WebFilterBar from "./WebFilterBar.svelte";

  let {
    scope = "main",
    initialQuery = "",
  }: {
    scope?: "main" | "supplemental";
    initialQuery?: string;
  } = $props();

  const visibilityFilter = $derived(
    scope === "supplemental" ? ("supplemental_only" as const) : ("main_only" as const)
  );
  const sources = $derived(libraryCache.sourcesByScope[visibilityFilter] ?? []);
  let loadingSources = $state(false);
  let sourcesLoadSeq = 0;
  let filterText = $state("");
  let sortField = $state<LibrarySortField>("added");
  let sortDir = $state<SortDirection>("desc");
  let failedIcons = $state<Record<number, boolean>>({});
  let failedEntryCovers = $state<Record<string, boolean>>({});

  let searchQuery = $state("");
  let searching = $state(false);
  let searchResult = $state<MultiSourceSearchResponse | null>(null);
  let searchProgress = $state<{ done: number; total: number } | null>(null);
  let searchSeq = 0;
  let searchController: AbortController | null = null;
  let openingEntryUrl = $state<string | null>(null);
  let entryOpenSeq = 0;

  let selectedSourceForFilter = $state<SavedSourceView | null>(null);
  let activeFilterSchema = $state<SiteFilterSchema>(emptyFilterSchema());
  let filterBarHostEl = $state<HTMLDivElement | null>(null);
  let loadingFilterSchema = $state(false);
  let applyingFilter = $state(false);
  let schemaReqSeq = 0;
  let schemaController: AbortController | null = null;
  let filterApplySeq = 0;
  let filterApplyController: AbortController | null = null;
  let isDestroyed = false;

  function cancelPendingSourceFetches() {
    searchSeq += 1;
    schemaReqSeq += 1;
    filterApplySeq += 1;
    entryOpenSeq += 1;
    searchController?.abort();
    searchController = null;
    schemaController?.abort();
    schemaController = null;
    filterApplyController?.abort();
    filterApplyController = null;
    searching = false;
    searchProgress = null;
    loadingFilterSchema = false;
    applyingFilter = false;
    openingEntryUrl = null;
  }

  onDestroy(() => {
    isDestroyed = true;
    sourcesLoadSeq += 1;
    cancelPendingSourceFetches();
  });

  let addModalOpen = $state(false);
  let addUrl = $state("");
  let addName = $state("");
  let addingSource = $state(false);

  let editTarget = $state<SavedSourceView | null>(null);
  let editName = $state("");
  let editBaseUrl = $state("");
  let editEnabled = $state(true);
  let savingEdit = $state(false);

  let confirmDeleteId = $state<number | null>(null);
  const modalGuard = createOverlayGuard(180);

  $effect(() => {
    if (!addModalOpen && !editTarget) return;
    const unregisterBack = router.registerBackInterceptor(() => {
      if (editTarget && !savingEdit) {
        editTarget = null;
        return true;
      }
      if (addModalOpen && !addingSource) {
        addModalOpen = false;
        return true;
      }
      return false;
    });
    return () => {
      unregisterBack();
    };
  });

  let lastInitQuery = "";
  const t = $derived(settingsStore.t);

  const typedLink = $derived.by(() => {
    const classified = classifyUrlInput(searchQuery);
    if (classified.kind !== "direct_link") return null;
    if (isLikelyDirectContentUrl(classified.url)) return null;
    return classified.url;
  });

  const activeFilterKey = $derived.by(() => {
    if (typedLink) return filterKeyFor(null, typedLink);
    if (selectedSourceForFilter) {
      return filterKeyFor(selectedSourceForFilter.id, selectedSourceForFilter.baseUrl);
    }
    return null;
  });

  const activeFilterValue = $derived.by(() => {
    const key = activeFilterKey;
    return key ? webFilterStore.getQuery(key) : emptyFilterQuery();
  });

  const activeFilterLabel = $derived.by(() => {
    if (typedLink) return hostFromUrl(typedLink);
    if (selectedSourceForFilter) return selectedSourceForFilter.displayName;
    return "";
  });

  const resolvedFilterSchema = $derived.by(() => {
    const key = activeFilterKey;
    const stored = key ? webFilterStore.getSchema(key) : null;
    return mergeFilterSchemas(stored, activeFilterSchema);
  });

  async function loadSources(showSpinner = !libraryCache.sourcesLoaded[visibilityFilter]) {
    const filter = visibilityFilter;
    const seq = ++sourcesLoadSeq;
    if (showSpinner) loadingSources = true;
    try {
      const fresh = await api.listSavedSources(filter);
      if (isDestroyed || seq !== sourcesLoadSeq) return;
      libraryCache.setSources(filter, fresh);
    } catch (err) {
      if (!isDestroyed && seq === sourcesLoadSeq && !libraryCache.sourcesLoaded[filter]) {
        toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
      }
    } finally {
      if (!isDestroyed && seq === sourcesLoadSeq) {
        loadingSources = false;
      }
    }
  }

  $effect(() => {
    const filter = visibilityFilter;
    cancelPendingSourceFetches();
    const showSkeleton = untrack(() => !libraryCache.sourcesLoaded[filter]);
    void loadSources(showSkeleton);
    return () => {
      cancelPendingSourceFetches();
    };
  });

  $effect(() => {
    const q = (initialQuery ?? "").trim();
    if (!q) {
      lastInitQuery = "";
      return;
    }
    if (q !== lastInitQuery) {
      lastInitQuery = q;
      searchQuery = q;
      void runSearch(q);
    }
  });

  $effect(() => {
    const link = typedLink;
    if (!link) return;
    const key = filterKeyFor(null, link);
    const cached = untrack(() => webFilterStore.getSchema(key));
    if (cached) {
      activeFilterSchema = cached;
      if (cached.tags.length > 0) {
        loadingFilterSchema = false;
        return;
      }
    } else {
      activeFilterSchema = emptyFilterSchema();
    }
    schemaController?.abort();
    const controller = new AbortController();
    schemaController = controller;
    const seq = ++schemaReqSeq;
    const timer = setTimeout(() => {
      if (isDestroyed || controller.signal.aborted || seq !== schemaReqSeq) return;
      loadingFilterSchema = true;
      void api
        .getWebFilterSchema({ url: link })
        .then((schema) => {
          if (isDestroyed || controller.signal.aborted || seq !== schemaReqSeq) return;
          const merged = mergeFilterSchemas(untrack(() => webFilterStore.getSchema(key)), schema);
          activeFilterSchema = merged;
          webFilterStore.setSchema(key, merged);
        })
        .catch(() => {
        })
        .finally(() => {
          if (!isDestroyed && seq === schemaReqSeq) loadingFilterSchema = false;
        });
    }, 350);
    return () => {
      clearTimeout(timer);
      controller.abort();
      if (seq === schemaReqSeq) {
        schemaReqSeq += 1;
        loadingFilterSchema = false;
      }
    };
  });

  async function openSourceFilters(src: SavedSourceView) {
    if (selectedSourceForFilter?.id === src.id && !typedLink) {
      selectedSourceForFilter = null;
      schemaController?.abort();
      schemaController = null;
      schemaReqSeq += 1;
      loadingFilterSchema = false;
      return;
    }
    if (typedLink) {
      searchQuery = "";
    }
    selectedSourceForFilter = src;
    const key = filterKeyFor(src.id, src.baseUrl);
    webFilterStore.setBaseUrl(key, src.baseUrl);
    const mergedInitial = mergeFilterSchemas(webFilterStore.getSchema(key), src.filterSchema);
    activeFilterSchema = mergedInitial;
    webFilterStore.setSchema(key, mergedInitial);

    if (typeof requestAnimationFrame !== "undefined") {
      requestAnimationFrame(() => {
        filterBarHostEl?.scrollIntoView({ behavior: "smooth", block: "nearest" });
      });
    }

    if (mergedInitial.tags.length === 0) {
      schemaController?.abort();
      const controller = new AbortController();
      schemaController = controller;
      const seq = ++schemaReqSeq;
      loadingFilterSchema = true;
      try {
        const fetched = await api.getWebFilterSchema({ sourceId: src.id });
        if (isDestroyed || controller.signal.aborted || seq !== schemaReqSeq) return;
        const merged = mergeFilterSchemas(webFilterStore.getSchema(key), fetched);
        activeFilterSchema = merged;
        webFilterStore.setSchema(key, merged);
      } catch {
      } finally {
        if (!isDestroyed && seq === schemaReqSeq) loadingFilterSchema = false;
      }
    }
  }

  async function applySourceFilters(nextQuery: CatalogFilterQuery) {
    const key = activeFilterKey;
    if (!key) return;
    const normalized = normalizeFilterQuery(nextQuery);
    const activeFiltersPayload = hasActiveFilters(normalized, resolvedFilterSchema)
      ? normalized
      : null;
    filterApplyController?.abort();
    const controller = new AbortController();
    filterApplyController = controller;
    const seq = ++filterApplySeq;
    webFilterStore.setQuery(key, normalized);
    applyingFilter = true;
    try {
      if (typedLink) {
        const baseForLink = resolveUnfilteredBaseUrl(typedLink);
        const cat = await api.browseCatalogUrl(baseForLink, 1, activeFiltersPayload, false);
        if (isDestroyed || controller.signal.aborted || seq !== filterApplySeq) return;
        const targetKey = filterKeyFor(cat.sourceId ?? undefined, cat.url);
        webFilterStore.setBaseUrl(targetKey, baseForLink);
        webFilterStore.setSchema(targetKey, mergeFilterSchemas(resolvedFilterSchema, cat.filterSchema));
        webFilterStore.setQuery(targetKey, normalized);
        router.goBrowse(cat.url, cat, false, cat.sourceId ?? undefined);
      } else if (selectedSourceForFilter) {
        const sid = selectedSourceForFilter.id;
        const baseForSrc = selectedSourceForFilter.baseUrl;
        const cat = await api.browseSavedSource(
          sid,
          normalized.query ?? null,
          1,
          activeFiltersPayload,
          false
        );
        if (isDestroyed || controller.signal.aborted || seq !== filterApplySeq) return;
        const targetKey = filterKeyFor(sid, cat.url);
        webFilterStore.setBaseUrl(targetKey, baseForSrc);
        webFilterStore.setSchema(targetKey, mergeFilterSchemas(resolvedFilterSchema, cat.filterSchema));
        webFilterStore.setQuery(targetKey, normalized);
        router.goBrowse(cat.url, cat, false, sid);
      }
    } catch (err) {
      if (!isDestroyed && !controller.signal.aborted && seq === filterApplySeq) {
        toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 4000);
      }
    } finally {
      if (!isDestroyed && seq === filterApplySeq) {
        applyingFilter = false;
      }
    }
  }

  function resetSourceFilters() {
    const key = activeFilterKey;
    if (key) webFilterStore.resetQuery(key);
  }

  const sortedFilteredSources = $derived.by(() => {
    const q = filterText.trim().toLowerCase();
    const list = q
      ? sources.filter(
          (s) =>
            s.displayName.toLowerCase().includes(q) ||
            s.baseUrl.toLowerCase().includes(q) ||
            s.sourceKind.toLowerCase().includes(q)
        )
      : [...sources];

    const mult = sortDir === "desc" ? -1 : 1;
    list.sort((a, b) => {
      if (sortField === "title") {
        const cmp = a.displayName.localeCompare(b.displayName, undefined, {
          sensitivity: "base",
        });
        if (cmp !== 0) return cmp * mult;
        return (a.createdAt - b.createdAt) * mult;
      }
      if (a.createdAt !== b.createdAt) {
        return (a.createdAt - b.createdAt) * mult;
      }
      return (a.id - b.id) * mult;
    });
    return list;
  });

  function mergeStreamGroup(
    existing: SourceSearchGroupView[],
    incoming: SourceSearchGroupView
  ): SourceSearchGroupView[] {
    const filtered = existing.filter((g) => g.source.id !== incoming.source.id);
    filtered.push(incoming);
    return filtered.sort((a, b) => {
      const aHas = a.entries.length > 0 ? 1 : 0;
      const bHas = b.entries.length > 0 ? 1 : 0;
      return bHas - aHas;
    });
  }

  async function runSearch(overrideQuery?: string) {
    const q = (overrideQuery ?? searchQuery).trim();
    if (!q) return;

    searchController?.abort();
    const controller = new AbortController();
    searchController = controller;
    const seq = ++searchSeq;

    const classified = classifyUrlInput(q);
    if (classified.kind === "direct_link" || classified.kind === "malformed_url") {
      const targetLink = classified.kind === "direct_link" ? classified.url : classified.raw;
      searching = true;
      searchProgress = null;
      try {
        const directContent =
          classified.kind === "direct_link" && isLikelyDirectContentUrl(targetLink);
        const key = filterKeyFor(null, targetLink);
        const existingFilters = webFilterStore.getQuery(key);
        const hasFilters =
          !directContent &&
          classified.kind === "direct_link" &&
          (existingFilters.includeTags.length > 0 ||
            existingFilters.excludeTags.length > 0 ||
            (existingFilters.minChapters ?? 0) > 0 ||
            (existingFilters.updatedWithin && existingFilters.updatedWithin !== "any") ||
            Object.keys(existingFilters.extra).length > 0);

        if (hasFilters) {
          const baseForLink = resolveUnfilteredBaseUrl(targetLink);
          const cat = await api.browseCatalogUrl(baseForLink, 1, existingFilters, false);
          if (isDestroyed || controller.signal.aborted || seq !== searchSeq) return;
          const targetKey = filterKeyFor(cat.sourceId ?? undefined, cat.url);
          webFilterStore.setBaseUrl(targetKey, baseForLink);
          webFilterStore.setSchema(targetKey, cat.filterSchema);
          webFilterStore.setQuery(targetKey, existingFilters);
          await loadSources();
          if (isDestroyed || controller.signal.aborted || seq !== searchSeq) return;
          router.goBrowse(cat.url, cat, false, cat.sourceId ?? undefined);
          return;
        }

        const res = await api.resolveUrl(targetLink);
        if (isDestroyed || controller.signal.aborted || seq !== searchSeq) return;
        await loadSources();
        if (isDestroyed || controller.signal.aborted || seq !== searchSeq) return;
        if (res.kind === "catalog" && res.catalog) {
          router.goBrowse(res.catalog.url, res.catalog, false, res.catalog.sourceId ?? undefined);
        } else if (res.manga) {
          libraryCache.setMangaDetail(res.manga);
          if (res.startAt) {
            router.goReader(res.manga.id, res.startAt.url);
          } else {
            router.goManga(res.manga.id);
          }
        }
      } catch (err) {
        if (!isDestroyed && !controller.signal.aborted && seq === searchSeq) {
          toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
        }
      } finally {
        if (!isDestroyed && seq === searchSeq) {
          searching = false;
        }
      }
      return;
    }

    searching = true;
    failedEntryCovers = {};
    searchProgress = null;
    searchResult = { query: q, groups: [] };
    try {
      const finalRes = await api.searchSavedSourcesStream(q, visibilityFilter, (ev) => {
        if (isDestroyed || controller.signal.aborted || seq !== searchSeq) return;
        if (ev.event === "started") {
          searchProgress = { done: 0, total: ev.total };
        } else if (ev.event === "group") {
          searchProgress = { done: ev.done, total: ev.total };
          const prev = searchResult?.groups ?? [];
          searchResult = {
            query: q,
            groups: mergeStreamGroup(prev, ev.group),
          };
        } else if (ev.event === "finished") {
          searchProgress = null;
        }
      });
      if (isDestroyed || controller.signal.aborted || seq !== searchSeq) return;
      searchResult = finalRes;
    } catch (err) {
      if (!isDestroyed && !controller.signal.aborted && seq === searchSeq) {
        toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
      }
    } finally {
      if (!isDestroyed && seq === searchSeq) {
        searching = false;
        searchProgress = null;
      }
    }
  }

  async function openCatalogEntry(
    entry: CatalogEntryView,
    triggerEl?: HTMLElement | null,
    siteLabel = ""
  ) {
    if (openingEntryUrl) return;
    const openSeq = ++entryOpenSeq;
    const coverEl = triggerEl?.querySelector<HTMLElement>("[data-hero-cover-src]") ?? null;
    openingEntryUrl = entry.url;
    try {
      const localHit = await api.lookupMangaByUrl(entry.url).catch(() => null);
      if (isDestroyed || openSeq !== entryOpenSeq) return;
      if (localHit) {
        libraryCache.setMangaDetail(localHit.manga);
        if (localHit.isStale) {
          libraryCache.markNeedsBackgroundRefresh(localHit.manga.id);
        }
        heroTransitionStore.captureFromElement(
          coverEl,
          localHit.manga.coverToken ?? entry.coverToken,
          localHit.manga.id
        );
        router.goManga(localHit.manga.id);
        return;
      }

      const tempId = libraryCache.registerPendingManga({
        url: entry.url,
        title: entry.title,
        coverToken: entry.coverToken,
        site: siteLabel,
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

  async function submitAddSource() {
    const raw = addUrl.trim();
    if (!raw || addingSource) return;
    addingSource = true;
    try {
      const placement = scope === "supplemental" ? "force_supplemental" : "auto";
      const saved = await api.addSavedSource(raw, addName.trim() || null, placement);
      addModalOpen = false;
      addUrl = "";
      addName = "";
      await loadSources();
      toasts.push(t.sourcesAddedToast(saved.displayName, saved.isSupplemental), "success", 3200);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 4000);
    } finally {
      addingSource = false;
    }
  }

  function startEditSource(src: SavedSourceView) {
    editTarget = src;
    editName = src.displayName;
    editBaseUrl = src.baseUrl;
    editEnabled = src.isEnabled;
  }

  async function submitEditSource() {
    if (!editTarget || savingEdit) return;
    savingEdit = true;
    try {
      await api.updateSavedSource(editTarget.id, {
        displayName: editName.trim() || editTarget.displayName,
        baseUrl: editBaseUrl.trim() || editTarget.baseUrl,
        isEnabled: editEnabled,
      });
      editTarget = null;
      await loadSources();
      toasts.push(t.sourcesUpdatedToast, "success", 2200);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3600);
    } finally {
      savingEdit = false;
    }
  }

  async function moveVisibility(src: SavedSourceView) {
    try {
      const patch = scope === "main" ? "move_to_supplemental" : "move_to_main";
      await api.updateSavedSource(src.id, { visibility: patch });
      if (selectedSourceForFilter?.id === src.id) selectedSourceForFilter = null;
      await loadSources();
      toasts.push(t.sourcesMovedToast, "info", 2400);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
    }
  }

  async function removeSource(id: number) {
    try {
      await api.deleteSavedSource(id);
      if (selectedSourceForFilter?.id === id) selectedSourceForFilter = null;
      confirmDeleteId = null;
      await loadSources();
      toasts.push(t.sourcesDeletedToast, "info", 2200);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
    }
  }

  function hostFromUrl(raw: string): string {
    try {
      const normalized = raw.includes("://") ? raw : `https://${raw}`;
      return new URL(normalized).hostname.replace(/^www\./i, "");
    } catch {
      return raw;
    }
  }

  function friendlyKind(kind: string): string {
    switch (kind) {
      case "madara":
        return "Madara";
      case "manga_themesia":
        return "Themesia";
      case "wp_comics":
        return "WPComics";
      case "flat_gallery":
        return "Gallery";
      case "fool_slide":
        return "FoolSlide";
      case "browser_only":
        return "Browser";
      default:
        return "Adaptive";
    }
  }

  const totalSearchHits = $derived(
    searchResult
      ? searchResult.groups.reduce((sum, g) => sum + g.entries.length, 0)
      : 0
  );
  export function openAddModal() {
    if (!modalGuard.canAct()) return;
    modalGuard.lock();
    addModalOpen = true;
  }
</script>

<div class="flex flex-col gap-4">
  {#if scope === "supplemental"}
    {#if loadingSources}
      <div class="flex flex-col gap-2">
        {#each Array(2) as _, i (i)}
          <div class="h-16 animate-pulse rounded-2xl" style="background-color: var(--surface-hover);"></div>
        {/each}
      </div>
    {:else if sources.length === 0}
      <div
        in:viewReveal|local={{ duration: 160, y: 6 }}
        class="card-surface flex flex-col items-center justify-center gap-2 py-10 text-center"
        style="color: var(--text-muted);"
      >
        <Compass size={22} strokeWidth={1.6} />
        <div class="text-[13px] font-semibold" style="color: var(--text);">{t.sourcesEmptyTitle}</div>
      </div>
    {:else}
      <div class="card-surface overflow-hidden">
        {#each sources as src, idx (src.id)}
          {@const animateStagger = shouldStaggerItem(idx, sources.length)}
          <div
            animate:flip={{ duration: flipDuration(175, sources.length) }}
            out:itemExit|local
            class:stagger-item={animateStagger}
            style={animateStagger ? `--stagger-delay: ${staggerDelay(idx, 16, 180, sources.length)}ms;` : undefined}
          >
            <article class="card-contain flex items-center gap-3 px-4 py-3">
              <div class="icon-tile text-xs font-bold">
                {#if src.iconToken && !failedIcons[src.id]}
                  <img
                    src={imgProxyUrl(src.iconToken)}
                    alt=""
                    loading="eager"
                    decoding="async"
                    onerror={() => {
                      failedIcons = { ...failedIcons, [src.id]: true };
                    }}
                    class="h-5 w-5 object-contain"
                  />
                {:else}
                  <span>{src.displayName.slice(0, 1).toUpperCase()}</span>
                {/if}
              </div>

              <div class="min-w-0 flex-1">
                <h3 class="truncate text-[14px] font-bold" style="color: var(--text);">{src.displayName}</h3>
                <div class="mt-0.5 truncate text-[11px]" style="color: var(--text-muted);">
                  {src.baseUrl}
                </div>
              </div>

              <div class="flex shrink-0 items-center gap-1.5">
                <button
                  type="button"
                  use:pressable
                  onclick={() => router.goBrowse(src.baseUrl, undefined, false, src.id)}
                  class="btn-secondary flex h-9 w-9 items-center justify-center rounded-xl"
                  aria-label={t.sourcesBrowseBtn}
                >
                  <ExternalLink size={14} />
                </button>

                <button
                  type="button"
                  use:pressable
                  onclick={() => {
                    if (!modalGuard.canAct()) return;
                    modalGuard.lock();
                    startEditSource(src);
                  }}
                  class="btn-secondary flex h-9 w-9 items-center justify-center rounded-xl"
                  style="color: var(--text-muted);"
                  aria-label={t.sourcesEditBtn}
                >
                  <Edit3 size={14} />
                </button>

                {#if confirmDeleteId === src.id}
                  <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex items-center gap-1">
                    <button
                      type="button"
                      use:pressable
                      onclick={() => void removeSource(src.id)}
                      class="btn-destructive-text inline-flex min-h-[36px] items-center gap-1 rounded-xl px-2.5 py-1 text-[11px]"
                    >
                      <Check size={12} />
                      <span>{t.sourcesDeleteBtn}</span>
                    </button>
                    <button
                      type="button"
                      use:pressable
                      onclick={() => {
                        confirmDeleteId = null;
                      }}
                      class="btn-secondary flex h-9 w-9 items-center justify-center rounded-xl"
                      style="color: var(--text-muted);"
                      aria-label={t.cancel}
                    >
                      <X size={13} />
                    </button>
                  </div>
                {:else}
                  <button
                    type="button"
                    use:pressable
                    onclick={() => {
                      confirmDeleteId = src.id;
                    }}
                    class="btn-destructive-text flex h-9 w-9 items-center justify-center rounded-xl"
                    aria-label={t.sourcesDeleteBtn}
                  >
                    <Trash2 size={14} />
                  </button>
                {/if}
              </div>
            </article>
            {#if idx < sources.length - 1}
              <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  {:else}
  <div class="flex flex-col gap-2.5 sm:flex-row sm:items-center">
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void runSearch();
      }}
      class="url-input-surface flex min-w-0 flex-1 items-center gap-2 px-3 py-2"
    >
      <Search size={15} class="shrink-0" style="color: var(--text-muted);" />
      <input
        type="text"
        bind:value={searchQuery}
        placeholder={t.sourcesSearchPlaceholder}
        class="min-w-0 flex-1 bg-transparent text-xs outline-none sm:text-sm"
        style="color: var(--text);"
      />
      {#if searchQuery}
        <span transition:badgePop|local class="inline-flex">
          <button
            type="button"
            onclick={() => {
              searchSeq += 1;
              searching = false;
              searchProgress = null;
              searchQuery = "";
              searchResult = null;
            }}
            class="gpu-press rounded-md p-0.5 opacity-70 hover:opacity-100"
            style="color: var(--text-muted);"
            aria-label={t.clearUrlBtn}
          >
            <X size={14} />
          </button>
        </span>
      {/if}
      <button
        type="submit"
        use:pressable
        disabled={searching || !searchQuery.trim()}
        class="btn-primary inline-flex shrink-0 items-center gap-1.5 rounded-lg px-3 py-1 text-xs disabled:opacity-45"
      >
        {#if searching}
          <LatticeLoader size="xs" tone="inherit" inline />
        {/if}
        <span>{t.sourcesSearchBtn}</span>
      </button>
    </form>

    <div class="flex shrink-0 items-center gap-2">
      <button
        type="button"
        use:pressable
        onclick={() => {
          if (!modalGuard.canAct()) return;
          modalGuard.lock();
          addModalOpen = true;
        }}
        class="btn-secondary inline-flex min-h-[38px] items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs"
      >
        <Plus size={14} />
        <span>{t.sourcesAddBtn}</span>
      </button>
    </div>
  </div>

  {#if typedLink || selectedSourceForFilter}
    <div bind:this={filterBarHostEl} transition:collapseReveal|local>
      <WebFilterBar
        schema={resolvedFilterSchema}
        value={activeFilterValue}
        loadingSchema={loadingFilterSchema}
        applying={applyingFilter}
        defaultExpanded={true}
        siteLabel={activeFilterLabel}
        onApply={(q) => void applySourceFilters(q)}
        onReset={resetSourceFilters}
        onClose={!typedLink && selectedSourceForFilter
          ? () => {
              selectedSourceForFilter = null;
              schemaController?.abort();
              schemaController = null;
              schemaReqSeq += 1;
              loadingFilterSchema = false;
            }
          : undefined}
      />
    </div>
  {/if}

  {#if searchResult}
    <div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-4">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <div class="text-sm font-semibold">
            {t.sourcesResultsHeading(searchResult.query, totalSearchHits)}
          </div>
          {#if searching && searchProgress}
            <span class="chip-neutral px-2.5 py-0.5 text-[11px]">
              <LatticeLoader size="xs" tone="inherit" inline />
              <span>{t.sourcesSearchProgress(searchProgress.done, searchProgress.total)}</span>
            </span>
          {/if}
        </div>
        <button
          type="button"
          use:pressable
          onclick={() => {
            searchSeq += 1;
            searching = false;
            searchProgress = null;
            searchResult = null;
          }}
          class="btn-secondary rounded-xl px-3 py-1.5 text-xs"
        >
          {t.sourcesClearSearchBtn}
        </button>
      </div>

      {#if searchResult.groups.length === 0 && searching}
        <div class="flex flex-col gap-3">
          {#each Array(2) as _, i (i)}
            <div class="card-surface h-32 animate-pulse"></div>
          {/each}
        </div>
      {:else if searchResult.groups.length === 0}
        <div class="card-surface py-10 text-center text-xs" style="color: var(--text-muted);">
          {t.sourcesSearchEmpty}
        </div>
      {:else}
        <div class="flex flex-col gap-4">
          {#each searchResult.groups as group (group.source.id)}
            <section class="card-surface flex flex-col gap-3 p-4">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex items-center gap-2">
                  <Globe size={15} style="color: var(--text);" />
                  <span class="text-sm font-bold">{group.source.displayName}</span>
                  <span class="chip-neutral px-2 py-0.5 text-[11px]">
                    {group.entries.length}
                  </span>
                </div>

                <button
                  type="button"
                  use:pressable
                  onclick={() =>
                    router.goBrowse(
                      group.source.baseUrl,
                      undefined,
                      false,
                      group.source.id
                    )}
                  class="btn-secondary inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs"
                >
                  <ExternalLink size={12} />
                  <span>{t.sourcesBrowseBtn}</span>
                </button>
              </div>

              {#if group.error}
                <div
                  class="flex items-center gap-2 rounded-xl border px-3 py-2 text-xs"
                  style="border-color: var(--border); background-color: var(--chip-bg); color: var(--text-muted);"
                >
                  <AlertTriangle size={13} style="color: var(--red-text);" />
                  <span class="truncate">{group.error}</span>
                </div>
              {:else if group.entries.length === 0}
                <div class="text-xs" style="color: var(--text-muted);">{t.sourcesSearchEmpty}</div>
              {:else}
                <div class="grid grid-cols-2 gap-3 sm:grid-cols-3">
                  {#each group.entries as entry, idx (entry.url)}
                    {@const busy = openingEntryUrl === entry.url}
                    {@const animateStagger = shouldStaggerItem(idx, group.entries.length)}
                    <button
                      type="button"
                      use:pressable
                      disabled={openingEntryUrl !== null}
                      onclick={(e) => void openCatalogEntry(entry, e.currentTarget, group.source.displayName)}
                      class="card-contain card-press card-surface flex flex-col overflow-hidden text-left disabled:opacity-70"
                      class:stagger-item={animateStagger}
                      style={animateStagger ? `--stagger-delay: ${staggerDelay(idx, 16, 180, group.entries.length)}ms;` : undefined}
                    >
                      <div
                        data-hero-cover-src
                        class="relative aspect-[3/4] w-full overflow-hidden"
                        style="background-color: var(--surface-inset);"
                      >
                        {#if entry.coverToken && !failedEntryCovers[entry.url]}
                          <img
                            src={imgProxyUrl(entry.coverToken)}
                            alt={entry.title}
                            loading="lazy"
                            onerror={() => {
                              failedEntryCovers = { ...failedEntryCovers, [entry.url]: true };
                            }}
                            class="h-full w-full object-cover"
                          />
                        {:else}
                          <div
                            class="flex h-full w-full items-center justify-center"
                            style="color: var(--text-muted);"
                          >
                            <BookOpen size={24} strokeWidth={1.5} />
                          </div>
                        {/if}
                        {#if entry.latestChapter}
                          <span class="glass-surface absolute bottom-1.5 left-1.5 max-w-[calc(100%-0.75rem)] truncate rounded-lg px-1.5 py-0.5 text-[10px] font-semibold">
                            {entry.latestChapter}
                          </span>
                        {/if}
                        {#if busy}
                          <div
                            transition:backdropFade|local={{ duration: 140 }}
                            class="modal-backdrop absolute inset-0 flex items-center justify-center text-white"
                          >
                            <LatticeLoader size="md" tone="inherit" />
                          </div>
                        {/if}
                      </div>
                      <div class="px-2.5 py-2">
                        <div class="line-clamp-2 text-[13px] font-bold leading-snug">{entry.title}</div>
                      </div>
                    </button>
                  {/each}
                </div>
              {/if}
            </section>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <ExtensionImportPanel
      onSourceAdded={() => {
        libraryCache.invalidateSources();
        void loadSources(false);
      }}
    />

    {#if sources.length > 0}
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="inset-field flex min-w-44 flex-1 items-center gap-2 px-2.5 py-1.5 sm:max-w-xs">
          <Search size={13} class="shrink-0" style="color: var(--text-muted);" />
          <input
            type="text"
            bind:value={filterText}
            placeholder={t.sourcesFilterPlaceholder}
            class="min-w-0 flex-1 bg-transparent text-xs outline-none"
          />
        </div>

        <div class="flex items-center gap-1.5">
          <span class="text-xs" style="color: var(--text-muted);">{t.sortByLabel}</span>
          <select
            bind:value={sortField}
            class="inset-field px-2.5 py-1.5 text-xs font-medium outline-none"
          >
            <option value="added">{t.sortDateAdded}</option>
            <option value="title">{t.sortTitleName}</option>
          </select>
          <button
            type="button"
            use:pressable
            onclick={() => {
              sortDir = sortDir === "desc" ? "asc" : "desc";
            }}
            class="btn-secondary inline-flex items-center gap-1 rounded-xl px-2.5 py-1.5 text-xs"
          >
            <ArrowDown size={13} class="chevron-rot" data-open={sortDir === "asc" ? "true" : "false"} />
            <span>{sortDir === "desc" ? t.sortDesc : t.sortAsc}</span>
          </button>
        </div>
      </div>
    {/if}

    {#if loadingSources}
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        {#each Array(3) as _, i (i)}
          <div class="h-28 animate-pulse rounded-2xl" style="background-color: var(--surface-hover);"></div>
        {/each}
      </div>
    {:else if sortedFilteredSources.length === 0}
      <div
        in:viewReveal|local={{ duration: 160, y: 6 }}
        class="card-surface flex flex-col items-center justify-center gap-2.5 py-12 text-center"
        style="color: var(--text-muted);"
      >
        <Compass size={26} strokeWidth={1.6} />
        <div class="text-sm font-semibold" style="color: var(--text);">{t.sourcesEmptyTitle}</div>
      </div>
    {:else}
      {@const visibleSources = sortedFilteredSources}
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        {#each visibleSources as src, idx (src.id)}
          {@const isSelectedFilter = selectedSourceForFilter?.id === src.id && !typedLink}
          {@const animateStagger = shouldStaggerItem(idx, visibleSources.length)}
          <div
            animate:flip={{ duration: flipDuration(175, visibleSources.length) }}
            out:itemExit|local
            class:stagger-item={animateStagger}
            style={animateStagger ? `--stagger-delay: ${staggerDelay(idx, 16, 180, visibleSources.length)}ms;` : undefined}
          >
            <article
              class="card-contain card-surface flex h-full flex-col justify-between gap-3 p-4 transition-colors"
              style="border-color: {isSelectedFilter
                ? 'var(--text)'
                : 'var(--border)'}; opacity: {src.isEnabled ? 1 : 0.62};"
            >
              <div class="flex items-start gap-3">
                <div class="icon-tile text-sm font-bold">
                  {#if src.iconToken && !failedIcons[src.id]}
                    <img
                      src={imgProxyUrl(src.iconToken)}
                      alt=""
                      loading="eager"
                      decoding="async"
                      onerror={() => {
                        failedIcons = { ...failedIcons, [src.id]: true };
                      }}
                      class="h-6 w-6 object-contain"
                    />
                  {:else}
                    <span>{src.displayName.slice(0, 1).toUpperCase()}</span>
                  {/if}
                </div>

                <div class="min-w-0 flex-1">
                  <div class="flex flex-wrap items-center gap-1.5">
                    <h3 class="truncate text-sm font-bold">{src.displayName}</h3>
                    <span class="chip-neutral px-1.5 py-0.5 text-[10px]">
                      {friendlyKind(src.sourceKind)}
                    </span>
                    {#if !src.isEnabled}
                      <span class="chip-red-text px-1.5 py-0.5 text-[10px]">
                        {t.sourcesDisabledBadge}
                      </span>
                    {/if}
                  </div>
                  <div class="mt-0.5 truncate text-xs" style="color: var(--text-muted);">
                    {hostFromUrl(src.baseUrl)}
                  </div>
                </div>
              </div>

              <div class="flex flex-wrap items-center justify-between gap-2 border-t pt-2.5" style="border-color: var(--divider);">
                <div class="flex items-center gap-1.5">
                  <button
                    type="button"
                    use:pressable
                    onclick={() => router.goBrowse(src.baseUrl, undefined, false, src.id)}
                    class="btn-primary inline-flex min-h-[38px] items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs"
                  >
                    <ExternalLink size={12} />
                    <span>{t.sourcesBrowseBtn}</span>
                  </button>
                  <button
                    type="button"
                    use:pressable
                    onclick={() => void openSourceFilters(src)}
                    class="inline-flex min-h-[38px] items-center gap-1 rounded-xl border px-2.5 py-1.5 text-xs font-semibold"
                    style="border-color: {isSelectedFilter
                      ? 'var(--primary-fill)'
                      : 'var(--border)'}; background-color: {isSelectedFilter
                      ? 'var(--primary-fill)'
                      : 'var(--chip-bg)'}; color: {isSelectedFilter ? 'var(--primary-fg)' : 'var(--text)'};"
                  >
                    <Filter size={11} />
                    <span>{t.sourcesFilterThisSiteBtn}</span>
                  </button>
                </div>

                <div class="flex items-center gap-1">
                  <button
                    type="button"
                    use:pressable
                    onclick={() => {
                      if (!modalGuard.canAct()) return;
                      modalGuard.lock();
                      startEditSource(src);
                    }}
                    class="btn-secondary flex h-9 w-9 items-center justify-center rounded-xl"
                    style="color: var(--text-muted);"
                    aria-label={t.sourcesEditBtn}
                  >
                    <Edit3 size={14} />
                  </button>

                  <button
                    type="button"
                    use:pressable
                    onclick={() => void moveVisibility(src)}
                    class="btn-secondary flex h-9 w-9 items-center justify-center rounded-xl"
                    style="color: var(--text-muted);"
                    aria-label={t.sourcesMoveToSuppBtn}
                  >
                    <ArrowLeftRight size={14} />
                  </button>

                  {#if confirmDeleteId === src.id}
                    <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex items-center gap-1">
                      <button
                        type="button"
                        use:pressable
                        onclick={() => void removeSource(src.id)}
                        class="btn-destructive-text inline-flex min-h-[36px] items-center gap-1 rounded-xl px-2.5 py-1 text-[11px]"
                      >
                        <Check size={12} />
                        <span>{t.sourcesDeleteBtn}</span>
                      </button>
                      <button
                        type="button"
                        use:pressable
                        onclick={() => {
                          confirmDeleteId = null;
                        }}
                        class="btn-secondary flex h-9 w-9 items-center justify-center rounded-xl"
                        style="color: var(--text-muted);"
                        aria-label={t.cancel}
                      >
                        <X size={13} />
                      </button>
                    </div>
                  {:else}
                    <button
                      type="button"
                      use:pressable
                      onclick={() => {
                        confirmDeleteId = src.id;
                      }}
                      class="btn-destructive-text flex h-9 w-9 items-center justify-center rounded-xl"
                      aria-label={t.sourcesDeleteBtn}
                    >
                      <Trash2 size={14} />
                    </button>
                  {/if}
                </div>
              </div>
            </article>
          </div>
        {/each}
      </div>
    {/if}
  {/if}
  {/if}
</div>

{#if addModalOpen}
  <div
    class="fixed inset-0 z-50 flex items-end justify-center p-0 sm:items-center sm:p-4"
    style="padding-top: max(1rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    role="dialog"
    aria-modal="true"
  >
    <button
      type="button"
      transition:backdropFade|local
      onclick={() => {
        if (!addingSource && modalGuard.canAct()) {
          modalGuard.lock();
          addModalOpen = false;
        }
      }}
      class="modal-backdrop fixed inset-0 border-0 p-0"
      aria-label={t.cancel}
    ></button>

    <form
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      onsubmit={(e) => {
        e.preventDefault();
        void submitAddSource();
      }}
      class="glass-sheet relative z-10 flex max-h-[calc(100dvh-1.5rem-var(--safe-top))] w-full max-w-md flex-col gap-3.5 overflow-y-auto overscroll-contain p-5 sm:max-h-[calc(100dvh-2rem-var(--safe-top)-var(--safe-bottom))] sm:rounded-3xl"
      style="padding-bottom: max(1.25rem, var(--safe-bottom));"
    >
      <div class="sheet-grabber -mt-2 sm:hidden" aria-hidden="true"></div>
      <div class="flex items-center justify-between">
        <h3 class="text-base font-bold">{t.sourcesAddModalTitle}</h3>
        <button
          type="button"
          onclick={() => (addModalOpen = false)}
          class="btn-secondary flex h-9 w-9 items-center justify-center rounded-xl"
          aria-label={t.cancel}
        >
          <X size={16} />
        </button>
      </div>

      <label class="flex flex-col gap-1.5 text-xs">
        <span class="font-semibold">{t.sourcesAddUrlLabel}</span>
        <input
          type="url"
          required
          bind:value={addUrl}
          placeholder={t.sourcesAddUrlPlaceholder}
          class="inset-field min-h-[42px] px-3 py-2 text-xs outline-none"
        />
      </label>

      <label class="flex flex-col gap-1.5 text-xs">
        <span class="font-semibold">{t.sourcesAddNameLabel}</span>
        <input
          type="text"
          bind:value={addName}
          placeholder={t.sourcesAddNamePlaceholder}
          class="inset-field min-h-[42px] px-3 py-2 text-xs outline-none"
        />
      </label>

      <div class="flex justify-end gap-2 pt-1">
        <button
          type="button"
          use:pressable
          onclick={() => (addModalOpen = false)}
          class="btn-secondary min-h-[42px] rounded-xl px-4 py-2 text-xs"
        >
          {t.cancel}
        </button>
        <button
          type="submit"
          use:pressable
          disabled={addingSource || !addUrl.trim()}
          class="btn-primary inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs disabled:opacity-50"
        >
          {#if addingSource}
            <LatticeLoader size="xs" tone="inherit" inline />
          {/if}
          <span>{t.sourcesSaveBtn}</span>
        </button>
      </div>
    </form>
  </div>
{/if}

{#if editTarget}
  <div
    class="fixed inset-0 z-50 flex items-end justify-center p-0 sm:items-center sm:p-4"
    style="padding-top: max(1rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    role="dialog"
    aria-modal="true"
  >
    <button
      type="button"
      transition:backdropFade|local
      onclick={() => {
        if (!savingEdit && modalGuard.canAct()) {
          modalGuard.lock();
          editTarget = null;
        }
      }}
      class="modal-backdrop fixed inset-0 border-0 p-0"
      aria-label={t.cancel}
    ></button>

    <form
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      onsubmit={(e) => {
        e.preventDefault();
        void submitEditSource();
      }}
      class="glass-sheet relative z-10 flex max-h-[calc(100dvh-1.5rem-var(--safe-top))] w-full max-w-md flex-col gap-3.5 overflow-y-auto overscroll-contain p-5 sm:max-h-[calc(100dvh-2rem-var(--safe-top)-var(--safe-bottom))] sm:rounded-3xl"
      style="padding-bottom: max(1.25rem, var(--safe-bottom));"
    >
      <div class="sheet-grabber -mt-2 sm:hidden" aria-hidden="true"></div>
      <div class="flex items-center justify-between">
        <h3 class="text-base font-bold">{t.sourcesEditModalTitle}</h3>
        <button
          type="button"
          onclick={() => (editTarget = null)}
          class="btn-secondary flex h-9 w-9 items-center justify-center rounded-xl"
          aria-label={t.cancel}
        >
          <X size={16} />
        </button>
      </div>

      <label class="flex flex-col gap-1.5 text-xs">
        <span class="font-semibold">{t.sourcesAddNameLabel}</span>
        <input
          type="text"
          required
          bind:value={editName}
          class="inset-field min-h-[42px] px-3 py-2 text-xs outline-none"
        />
      </label>

      <label class="flex flex-col gap-1.5 text-xs">
        <span class="font-semibold">{t.sourcesMirrorLabel}</span>
        <input
          type="url"
          required
          bind:value={editBaseUrl}
          class="inset-field min-h-[42px] px-3 py-2 text-xs outline-none"
        />
      </label>

      <div class="inset-field flex min-h-[44px] items-center justify-between px-3 py-2 text-xs">
        <span class="font-semibold">{t.sourcesEnabledLabel}</span>
        <SquishSwitch
          size="sm"
          checked={editEnabled}
          ariaLabel={t.sourcesEnabledLabel}
          onchange={(v) => {
            editEnabled = v;
          }}
        />
      </div>

      {#if scope === "supplemental" && editTarget}
        <button
          type="button"
          use:pressable
          onclick={() => {
            const target = editTarget;
            if (!target) return;
            editTarget = null;
            void moveVisibility(target);
          }}
          class="btn-secondary inline-flex min-h-[40px] items-center justify-center gap-1.5 rounded-xl px-3 py-2 text-xs"
        >
          <ArrowLeftRight size={13} />
          <span>{t.sourcesMoveToMainBtn}</span>
        </button>
      {/if}

      <div class="flex justify-end gap-2 pt-1">
        <button
          type="button"
          use:pressable
          onclick={() => (editTarget = null)}
          class="btn-secondary min-h-[42px] rounded-xl px-4 py-2 text-xs"
        >
          {t.cancel}
        </button>
        <button
          type="submit"
          use:pressable
          disabled={savingEdit}
          class="btn-primary inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs disabled:opacity-50"
        >
          {#if savingEdit}
            <LatticeLoader size="xs" tone="inherit" inline />
          {/if}
          <span>{t.sourcesSaveBtn}</span>
        </button>
      </div>
    </form>
  </div>
{/if}
