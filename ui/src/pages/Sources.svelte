<script lang="ts">
  import { Check, Compass, ExternalLink, Globe, Trash2, X } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../lib/api";
  import EmptyStateCard from "../lib/components/EmptyStateCard.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import SortBar from "../lib/components/SortBar.svelte";
  import { popoverPop, pressable } from "../lib/motion";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import { classifyUrlInput, isLikelyDirectContentUrl } from "../lib/urlInput";
  import type { LibrarySortField, SavedSourceView, SortDirection } from "../lib/types";

  let { initialQuery = "" }: { initialQuery?: string } = $props();

  let urlValue = $state("");
  let submitting = $state(false);
  let loading = $state(!libraryCache.sourcesLoaded["main_only"]);
  let sortField = $state<LibrarySortField>("added");
  let sortDir = $state<SortDirection>("desc");
  let failedIcons = $state<Record<number, boolean>>({});
  let confirmDeleteId = $state<number | null>(null);
  let deletingId = $state<number | null>(null);

  const t = $derived(settingsStore.t);
  const rawSources = $derived(libraryCache.sourcesByScope["main_only"] ?? []);

  const sources = $derived.by(() => {
    const list = [...rawSources];
    const dir = sortDir === "asc" ? 1 : -1;
    list.sort((a, b) => {
      if (sortField === "title") {
        return a.displayName.localeCompare(b.displayName, undefined, { sensitivity: "base" }) * dir;
      }
      return (a.createdAt - b.createdAt) * dir;
    });
    return list;
  });

  const sortOptions = $derived([
    { id: "added", label: "Date" },
    { id: "title", label: t.sortTitleName },
  ]);

  async function loadSources(showSpinner = false) {
    if (showSpinner && !libraryCache.sourcesLoaded["main_only"]) {
      loading = true;
    }
    try {
      const list = await api.listSavedSources("main_only");
      libraryCache.setSources("main_only", list);
    } catch {
    } finally {
      loading = false;
    }
  }

  let lastRefreshSeq = -1;

  onMount(() => {
    lastRefreshSeq = router.transitionSeq;
    if (initialQuery) {
      urlValue = initialQuery;
    }
    void loadSources(!libraryCache.sourcesLoaded["main_only"]);
  });

  $effect(() => {
    const q = initialQuery;
    if (router.current.name === "sources" && q) {
      urlValue = q;
    }
  });

  $effect(() => {
    const seq = router.transitionSeq;
    const isSources = router.current.name === "sources";
    const loaded = Boolean(libraryCache.sourcesLoaded["main_only"]);
    if (!isSources) return;
    if (seq !== lastRefreshSeq || !loaded) {
      lastRefreshSeq = seq;
      void loadSources(!loaded);
    }
  });

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    const raw = urlValue.trim();
    if (!raw || submitting) return;
    const classified = classifyUrlInput(raw);
    if (classified.kind !== "direct_link") {
      toasts.push(t.errInvalidUrlTitle, "error", 2800);
      return;
    }
    submitting = true;
    try {
      const targetUrl = classified.url;
      if (isLikelyDirectContentUrl(targetUrl)) {
        const res = await api.importMangaFromUrl(targetUrl);
        urlValue = "";
        libraryCache.invalidateSources();
        libraryCache.setMangaDetail(res.manga);
        router.goManga(res.manga.id);
      } else {
        const added = await api.addSavedSource(targetUrl, undefined, "force_main");
        urlValue = "";
        libraryCache.invalidateSources();
        await loadSources(false);
        toasts.push(added.displayName, "success", 2000);
      }
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 4000);
    } finally {
      submitting = false;
    }
  }

  function openSource(src: SavedSourceView) {
    router.goBrowse(src.baseUrl, undefined, false, src.id);
  }

  async function openExternal(src: SavedSourceView) {
    try {
      await api.openExternalUrl(src.baseUrl);
    } catch {
    }
  }

  async function removeSource(src: SavedSourceView) {
    if (deletingId !== null) return;
    deletingId = src.id;
    try {
      await api.deleteSavedSource(src.id);
      confirmDeleteId = null;
      libraryCache.invalidateSources();
      await loadSources(false);
      toasts.push(t.sourcesDeletedToast, "info", 2200);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3600);
    } finally {
      deletingId = null;
    }
  }
</script><div
  class="flex flex-col gap-3.5 pt-1"
  style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
>
  <h1 class="page-title">{t.navSources}</h1>

  <form onsubmit={handleSubmit} class="url-input-surface flex h-[44px] items-center gap-2 px-3.5">
    <input
      type="url"
      bind:value={urlValue}
      placeholder="URL"
      autocomplete="off"
      autocapitalize="off"
      spellcheck={false}
      disabled={submitting}
      aria-label="URL"
      class="min-w-0 flex-1 bg-transparent text-[14px] font-medium outline-none placeholder:text-[var(--text-subtle)]"
      style="color: var(--text);"
    />
    {#if submitting}
      <LatticeLoader size="xs" />
    {/if}
  </form>

  {#if loading}
    <div class="card-surface overflow-hidden">
      {#each Array.from({ length: 5 }) as _, i (i)}
        <div class="flex items-center gap-3 px-4 py-3">
          <div class="icon-tile animate-pulse"></div>
          <div class="min-w-0 flex-1">
            <div class="h-3.5 w-2/5 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
            <div class="mt-1.5 h-3 w-3/5 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
          </div>
        </div>
      {/each}
    </div>
  {:else if sources.length === 0}
    <EmptyStateCard message={t.sourcesEmptyTitle} />
  {:else}
    <SortBar
      variant="colon"
      prefix="Sort"
      options={sortOptions}
      value={sortField}
      direction={sortDir}
      directionLabels={{ desc: t.newestFirst, asc: t.oldestFirst }}
      onSelect={(id) => {
        sortField = id as LibrarySortField;
      }}
      onToggleDirection={(dir) => {
        sortDir = dir;
      }}
    />

    <div class="card-surface list-contain list-fade-mask overflow-hidden pb-6">
      {#each sources as src, idx (src.id)}
        {#if idx > 0}
          <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>
        {/if}
        <div class="flex flex-col gap-2.5 px-4 py-3">
          <div class="flex items-center gap-3">
            <span class="icon-tile">
              {#if src.iconToken && !failedIcons[src.id]}
                <img
                  src={imgProxyUrl(src.iconToken)}
                  alt=""
                  loading="lazy"
                  decoding="async"
                  onerror={() => {
                    failedIcons = { ...failedIcons, [src.id]: true };
                  }}
                  class="h-full w-full object-cover"
                />
              {:else}
                <Globe size={16} strokeWidth={1.8} style="color: var(--text-muted);" />
              {/if}
            </span>
            <div class="min-w-0 flex-1">
              <div class="truncate text-[14px] font-bold leading-snug" style="color: var(--text);">
                {src.displayName}
              </div>
              <div class="truncate text-[11.5px] leading-snug" style="color: var(--text-muted);">
                URL: {src.baseUrl}
              </div>
            </div>
          </div>

          <div class="flex items-center gap-2">
            {#if confirmDeleteId === src.id}
              <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex min-w-0 flex-1 items-center gap-2">
                <button
                  type="button"
                  use:pressable
                  disabled={deletingId === src.id}
                  onclick={() => void removeSource(src)}
                  aria-label={`${t.sourcesDeleteBtn}: ${src.displayName}`}
                  class="btn-destructive-text press-spring inline-flex min-h-[36px] min-w-0 flex-1 items-center justify-center gap-1.5 rounded-[12px] px-3 text-[12px] disabled:opacity-50"
                >
                  {#if deletingId === src.id}
                    <LatticeLoader size="xs" tone="inherit" inline />
                  {:else}
                    <Check size={14} strokeWidth={2} class="shrink-0" />
                  {/if}
                  <span class="truncate">{t.sourcesDeleteBtn}</span>
                </button>

                <button
                  type="button"
                  use:pressable
                  disabled={deletingId === src.id}
                  onclick={() => {
                    confirmDeleteId = null;
                  }}
                  aria-label={t.cancel}
                  class="btn-secondary press-spring inline-flex min-h-[36px] shrink-0 items-center justify-center gap-1.5 rounded-[12px] px-3 text-[12px] disabled:opacity-50"
                  style="color: var(--text-muted);"
                >
                  <X size={14} strokeWidth={2} class="shrink-0" />
                  <span class="truncate">{t.cancel}</span>
                </button>
              </div>
            {:else}
              <button
                type="button"
                use:pressable
                onclick={() => openSource(src)}
                aria-label={`${t.sourcesBrowseBtn}: ${src.displayName}`}
                class="btn-secondary press-spring inline-flex min-h-[36px] min-w-0 flex-1 items-center justify-center gap-1.5 rounded-[12px] px-3 text-[12px]"
              >
                <Compass size={14} strokeWidth={2} class="shrink-0" />
                <span class="truncate">{t.sourcesBrowseBtn}</span>
              </button>

              <button
                type="button"
                use:pressable
                onclick={() => void openExternal(src)}
                aria-label={`${t.openInBrowserBtn}: ${src.displayName}`}
                class="btn-secondary press-spring inline-flex min-h-[36px] max-w-[55%] shrink-0 items-center justify-center gap-1.5 rounded-[12px] px-3 text-[12px]"
                style="color: var(--text-muted);"
              >
                <ExternalLink size={14} strokeWidth={1.9} class="shrink-0" />
                <span class="truncate">{t.openInBrowserBtn}</span>
              </button>

              <button
                type="button"
                use:pressable
                onclick={() => {
                  confirmDeleteId = src.id;
                }}
                aria-label={`${t.sourcesDeleteBtn}: ${src.displayName}`}
                class="btn-destructive-text press-spring inline-flex h-[36px] w-[36px] shrink-0 items-center justify-center rounded-[12px]"
              >
                <Trash2 size={14} strokeWidth={1.9} class="shrink-0" />
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>
