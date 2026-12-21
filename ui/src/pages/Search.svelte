<script lang="ts">
  import { Bookmark, BookOpen, Check, Globe, Play, Search, X } from "lucide-svelte";
  import { onDestroy, onMount } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../lib/api";
  import { isMetadataOnlyChapterUrl } from "../lib/comicFormats";
  import CoverZoomModal from "../lib/components/CoverZoomModal.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import { pressable, viewReveal } from "../lib/motion";
  import { formatSiteLabel } from "../lib/siteLabel";
  import { fetchFailureStore } from "../lib/stores/fetchFailure.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import { sanitizeTagList } from "../lib/tagSanitizer";
  import type {
    CatalogEntryView,
    ChapterRefView,
    MangaView,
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

  let nextResolveRequestId = 1;
  let queryInput = $state("");
  let inputEl = $state<HTMLInputElement | null>(null);
  let loading = $state(false);
  let pasting = $state(false);
  let bookmarkBusy = $state(false);

  let foundManga = $state<MangaView | null>(null);
  let resolvedStartAt = $state<ChapterRefView | null>(null);
  let resolvedLink = $state("");
  let lastResolvedInput = $state("");
  let descExpanded = $state(false);
  let coverLoaded = $state(false);
  let coverError = $state(false);
  let fullCoverFallback = $state(false);
  let zoomOpen = $state(false);
  let linkCopied = $state(false);

  let searchingSources = $state(false);
  let sourceSearchQuery = $state("");
  let sourceSearchDone = $state(0);
  let sourceSearchTotal = $state(0);
  let sourceGroups = $state<SourceSearchGroupView[]>([]);
  let failedResultCovers = $state<Record<string, boolean>>({});

  let isDestroyed = false;
  let submitSeq = 0;
  let activeRequestId: number | null = null;
  let copyTimer: number | null = null;

  const t = $derived(settingsStore.t);
  const trimmedQuery = $derived(queryInput.trim());
  const hasInput = $derived(trimmedQuery.length > 0);
  const inputKind = $derived(trimmedQuery ? classifyUrlInput(trimmedQuery).kind : "empty");
  const showResultCard = $derived(hasInput && foundManga !== null);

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
    const needle = trimmedQuery.toLowerCase();
    return localLibraryItems
      .filter((item) => {
        const siteLabel = formatSiteLabel(item.site).toLowerCase();
        return (
          item.title.toLowerCase().includes(needle) ||
          siteLabel.includes(needle) ||
          (item.latestChapterName?.toLowerCase().includes(needle) ?? false)
        );
      })
      .slice(0, 12);
  });

  const nonEmptySourceGroups = $derived(
    sourceGroups.filter((g) => g.entries.length > 0)
  );

  const displayTags = $derived.by(() => {
    if (!foundManga) return [] as string[];
    return sanitizeTagList(
      [...(foundManga.genres ?? []), ...(foundManga.tags ?? [])],
      foundManga.site
    );
  });

  const trimmedDescription = $derived((foundManga?.description ?? "").trim());

  const displayLink = $derived(
    resolvedLink || foundManga?.canonicalUrl || foundManga?.url || ""
  );

  const coverSrc = $derived.by(() => {
    const tok = foundManga?.coverToken;
    if (!tok) return "";
    return fullCoverFallback ? imgProxyUrl(tok) : imgProxyUrl(tok, false, { full: true });
  });

  onMount(() => {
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
  });

  $effect(() => {
    if (router.current.name !== "search") {
      if (zoomOpen) zoomOpen = false;
      if (inputEl && document.activeElement === inputEl) {
        inputEl.blur();
      }
    }
  });

  function isCancelledError(err: unknown): boolean {
    if (typeof err === "object" && err !== null && "kind" in err) {
      const k = (err as { kind?: unknown }).kind;
      return typeof k === "string" && k.trim().toLowerCase() === "cancelled";
    }
    return false;
  }

  function resetFoundResult() {
    foundManga = null;
    resolvedStartAt = null;
    resolvedLink = "";
    lastResolvedInput = "";
    descExpanded = false;
    coverLoaded = false;
    coverError = false;
    fullCoverFallback = false;
    zoomOpen = false;
  }

  function resetKeywordSearch() {
    searchingSources = false;
    sourceSearchQuery = "";
    sourceSearchDone = 0;
    sourceSearchTotal = 0;
    sourceGroups = [];
  }

  function cancelActiveWork() {
    submitSeq += 1;
    const reqId = activeRequestId;
    activeRequestId = null;
    loading = false;
    searchingSources = false;
    if (reqId !== null) {
      activeRequestId = null;
    }
  }

  onDestroy(() => {
    isDestroyed = true;
    if (copyTimer !== null) {
      window.clearTimeout(copyTimer);
      copyTimer = null;
    }
    if (loading || searchingSources || activeRequestId !== null) {
      cancelActiveWork();
    }
  });

  async function runSearchOrResolve(raw?: string) {
    const target = (raw ?? queryInput).trim();
    if (!target) {
      cancelActiveWork();
      resetFoundResult();
      resetKeywordSearch();
      return;
    }

    const classified = classifyUrlInput(target);
    if (classified.kind === "direct_link") {
      await resolveDirectUrl(classified.url, target);
      return;
    }

    await runKeywordSourceSearch(target);
  }

  function isCatalogPageError(err: unknown): boolean {
    if (typeof err === "object" && err !== null && "message" in err) {
      const m = (err as { message?: unknown }).message;
      return typeof m === "string" && m.includes("CATALOG_PAGE:");
    }
    return typeof err === "string" && err.includes("CATALOG_PAGE:");
  }

  async function resolveDirectUrl(directUrl: string, rawTarget: string, explicitRetry = false) {
    cancelActiveWork();
    resetKeywordSearch();
    const seq = ++submitSeq;
    const reqId = nextResolveRequestId++;
    activeRequestId = reqId;
    loading = true;
    resetFoundResult();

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
      activeRequestId = null;
      return;
    }

    if (!isLikelyDirectContentUrl(directUrl)) {
      loading = false;
      activeRequestId = null;
      router.goBrowse(directUrl);
      return;
    }

    try {
      const res = await api.importMangaFromUrl(directUrl);
      if (isDestroyed || seq !== submitSeq) return;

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
        activeRequestId = null;
      }
    }
  }

  async function runKeywordSourceSearch(keyword: string) {
    cancelActiveWork();
    resetFoundResult();
    const seq = ++submitSeq;
    searchingSources = true;
    sourceSearchQuery = keyword;
    sourceSearchDone = 0;
    sourceSearchTotal = 0;
    sourceGroups = [];
    failedResultCovers = {};

    try {
      const res = await api.searchSavedSourcesStream(keyword, "all", (ev) => {
        if (isDestroyed || seq !== submitSeq) return;
        if (ev.event === "started") {
          sourceSearchTotal = ev.total;
        } else if (ev.event === "group") {
          sourceSearchDone = ev.done;
          sourceSearchTotal = ev.total;
          sourceGroups = [...sourceGroups, ev.group];
        } else if (ev.event === "finished") {
          sourceSearchDone = ev.total;
          sourceSearchTotal = ev.total;
        }
      });
      if (isDestroyed || seq !== submitSeq) return;
      if (res?.groups && sourceGroups.length === 0) {
        sourceGroups = res.groups;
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

  function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    void runSearchOrResolve(queryInput);
  }

  function handleInput() {
    const trimmed = queryInput.trim();
    if (trimmed.length === 0) {
      cancelActiveWork();
      resetFoundResult();
      resetKeywordSearch();
    } else if (foundManga && lastResolvedInput && trimmed !== lastResolvedInput) {
      resetFoundResult();
    }
  }

  function handleNativePaste(e: ClipboardEvent) {
    const pasted = e.clipboardData?.getData("text")?.trim() ?? "";
    if (!pasted) return;
    const candidate = extractSharedUrl(pasted) ?? pasted;
    if (classifyUrlInput(candidate).kind === "direct_link") {
      e.preventDefault();
      queryInput = candidate;
      void runSearchOrResolve(candidate);
    }
  }

  function clearInput() {
    cancelActiveWork();
    queryInput = "";
    resetFoundResult();
    resetKeywordSearch();
    inputEl?.focus();
  }

  async function pasteFromClipboard() {
    if (pasting) return;
    pasting = true;
    try {
      let nativeReadSucceeded = false;
      try {
        const nativeText = await api.readClipboardText();
        nativeReadSucceeded = true;
        if (nativeText && nativeText.trim().length > 0) {
          const next = extractSharedUrl(nativeText) ?? nativeText.trim();
          queryInput = next;
          void runSearchOrResolve(next);
          return;
        }
      } catch {
      }

      if (
        typeof navigator !== "undefined" &&
        navigator.clipboard &&
        typeof navigator.clipboard.readText === "function"
      ) {
        try {
          const rawText = (await navigator.clipboard.readText()).trim();
          if (rawText) {
            const next = extractSharedUrl(rawText) ?? rawText;
            queryInput = next;
            void runSearchOrResolve(next);
            return;
          }
          toasts.push(t.clipboardEmptyError, "info", 2400);
          inputEl?.focus();
          return;
        } catch (err) {
          if (nativeReadSucceeded) {
            toasts.push(t.clipboardEmptyError, "info", 2400);
            inputEl?.focus();
            return;
          }
          const name = err instanceof Error ? err.name : "";
          if (name === "NotAllowedError" || name === "SecurityError") {
            toasts.push(t.clipboardPermissionError, "info", 3200);
          } else {
            toasts.push(t.clipboardUnsupportedError, "info", 2800);
          }
          inputEl?.focus();
          return;
        }
      }

      toasts.push(
        nativeReadSucceeded ? t.clipboardEmptyError : t.clipboardUnsupportedError,
        "info",
        2400
      );
      inputEl?.focus();
    } finally {
      pasting = false;
    }
  }

  function handleCoverError() {
    if (!fullCoverFallback) {
      fullCoverFallback = true;
    } else {
      coverError = true;
    }
  }

  async function copyLink() {
    const target = displayLink;
    if (!target) return;
    let copied = false;
    try {
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(target);
        copied = true;
      }
    } catch {
      copied = false;
    }
    if (!copied && typeof document !== "undefined") {
      try {
        const ta = document.createElement("textarea");
        ta.value = target;
        ta.setAttribute("readonly", "");
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        copied = document.execCommand("copy");
        document.body.removeChild(ta);
      } catch {
        copied = false;
      }
    }
    if (copied) {
      linkCopied = true;
      if (copyTimer !== null) window.clearTimeout(copyTimer);
      copyTimer = window.setTimeout(() => {
        linkCopied = false;
        copyTimer = null;
      }, 1500);
      toasts.push(t.syncCopied, "info", 1600);
    }
  }

  async function openExternalLink() {
    if (!displayLink) return;
    try {
      await api.openExternalUrl(displayLink);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3000);
    }
  }

  async function toggleBookmark() {
    if (!foundManga || bookmarkBusy) return;
    bookmarkBusy = true;
    try {
      const next = await api.toggleBookmark(foundManga.id);
      foundManga = { ...foundManga, bookmarked: next };
      libraryCache.setMangaDetail(foundManga);
      if (!next) {
        libraryCache.removeBookmarkItem(foundManga.id);
      } else {
        libraryCache.invalidateBookmarks();
      }
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3000);
    } finally {
      bookmarkBusy = false;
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

  function openSourceCatalogEntry(entry: CatalogEntryView, siteName: string) {
    const tempId = libraryCache.registerPendingManga({
      url: entry.url,
      title: entry.title,
      coverToken: entry.coverToken,
      site: siteName,
      genres: entry.genres ?? [],
      status: entry.status ?? null,
      latestChapter: entry.latestChapter ?? null,
    });
    libraryCache.setMangaPreview({
      id: tempId,
      title: entry.title,
      coverToken: entry.coverToken,
      site: siteName,
      isCompleted: false,
      unreadCount: 0,
      bookmarked: false,
    });
    router.goManga(tempId);
  }

  function openMangaDetail() {
    if (!foundManga) return;
    libraryCache.setMangaDetail(foundManga);
    router.goManga(foundManga.id);
  }

  function openOrRead() {
    if (!foundManga) return;
    libraryCache.setMangaDetail(foundManga);
    if (resolvedStartAt && !isMetadataOnlyChapterUrl(resolvedStartAt.url)) {
      router.goReader(foundManga.id, resolvedStartAt.url);
      return;
    }
    router.goManga(foundManga.id);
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
        disabled={loading || searchingSources}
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

  {#if showResultCard && foundManga}
    <section
      in:viewReveal|local={{ duration: 190, y: 8 }}
      class="card-surface flex flex-col gap-3 rounded-[24px] p-3.5"
    >
      <div class="grid grid-cols-[minmax(0,45%)_minmax(0,55%)] items-stretch gap-3">
        <button
          type="button"
          use:pressable
          onclick={() => {
            if (foundManga?.coverToken) zoomOpen = true;
          }}
          aria-label={foundManga.title}
          class="press-spring relative min-h-[212px] w-full overflow-hidden rounded-[16px] border"
          style="background-color: var(--surface-inset); border-color: var(--border);"
        >
          {#if foundManga.coverToken && !coverError}
            <img
              src={coverSrc}
              alt={foundManga.title}
              decoding="async"
              onload={() => {
                coverLoaded = true;
              }}
              onerror={handleCoverError}
              class="absolute inset-0 h-full w-full object-cover transition-opacity duration-200 {coverLoaded
                ? 'opacity-100'
                : 'opacity-0'}"
            />
          {:else}
            <div
              class="absolute inset-0 flex items-center justify-center"
              style="color: var(--text-muted);"
              aria-hidden="true"
            >
              <BookOpen size={28} strokeWidth={1.5} class="opacity-45" />
            </div>
          {/if}
        </button>

        <div class="flex min-w-0 flex-col gap-2">
          <button
            type="button"
            use:pressable
            onclick={openMangaDetail}
            class="press-spring rounded-[14px] border px-3 py-2.5 text-left"
            style="background-color: var(--surface-inset); border-color: var(--border);"
          >
            <h2
              class="line-clamp-3 text-[16px] font-extrabold leading-[1.22] tracking-[-0.02em]"
              style="color: var(--text);"
            >
              {foundManga.title}
            </h2>
          </button>

          <div
            class="rounded-[12px] border px-3 py-2 text-[12.5px] font-semibold tabular-nums"
            style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text-muted);"
          >
            {t.chapterCount(foundManga.chapters.length)}
          </div>

          <div
            class="reader-no-scrollbar min-h-[76px] max-h-[152px] flex-1 overflow-y-auto rounded-[14px] border p-2.5"
            style="background-color: var(--surface-inset); border-color: var(--border);"
          >
            {#if displayTags.length > 0}
              <div class="flex flex-wrap content-start gap-1.5">
                {#each displayTags as tag (tag)}
                  <span
                    class="rounded-full border px-2.5 py-0.5 text-[11px] font-semibold leading-snug"
                    style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
                  >
                    {tag}
                  </span>
                {/each}
              </div>
            {/if}
          </div>
        </div>
      </div>

      {#if trimmedDescription}
        <button
          type="button"
          onclick={() => {
            descExpanded = !descExpanded;
          }}
          class="w-full rounded-[16px] border px-3.5 py-3 text-left"
          style="background-color: var(--surface-inset); border-color: var(--border);"
        >
          <p
            class="text-[13px] leading-[1.55] {descExpanded ? '' : 'line-clamp-4'}"
            style="color: var(--text-muted);"
          >
            {trimmedDescription}
          </p>
        </button>
      {/if}

      {#if displayLink}
        <div
          class="flex h-[44px] items-center gap-2 rounded-[14px] border pl-3.5 pr-1.5"
          style="background-color: var(--surface-inset); border-color: var(--border);"
        >
          <button
            type="button"
            onclick={() => void openExternalLink()}
            class="min-w-0 flex-1 truncate text-left text-[12.5px] font-medium"
            style="color: var(--text-muted);"
          >
            {displayLink}
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => void copyLink()}
            aria-label={t.syncCopyCode}
            class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-[10px] border"
            style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
          >
            {#if linkCopied}
              <Check size={15} strokeWidth={2.2} />
            {:else}
              <svg
                width="16"
                height="16"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="1.85"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                <rect x="5" y="3.5" width="14" height="17" rx="2.2" />
                <line x1="8.5" y1="8.5" x2="15.5" y2="8.5" />
                <line x1="8.5" y1="12" x2="15.5" y2="12" />
                <line x1="8.5" y1="15.5" x2="15.5" y2="15.5" />
              </svg>
            {/if}
          </button>
        </div>
      {/if}

      <div class="grid grid-cols-2 gap-2.5">
        <button
          type="button"
          use:pressable
          disabled={bookmarkBusy}
          onclick={() => void toggleBookmark()}
          aria-label={t.navBookmarks}
          aria-pressed={foundManga.bookmarked}
          class="press-spring flex h-12 items-center justify-center rounded-[16px] border disabled:opacity-55"
          style={foundManga.bookmarked
            ? "background-color: var(--primary-fill); border-color: var(--primary-fill); color: var(--primary-fg);"
            : "background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"}
        >
          <Bookmark
            size={20}
            strokeWidth={foundManga.bookmarked ? 2.1 : 1.9}
            fill={foundManga.bookmarked ? "currentColor" : "none"}
          />
        </button>

        <button
          type="button"
          use:pressable
          onclick={openOrRead}
          aria-label={t.startReading}
          class="btn-primary press-spring flex h-12 items-center justify-center rounded-[16px]"
        >
          <Play size={20} strokeWidth={2} />
        </button>
      </div>
    </section>
  {:else if hasInput && inputKind !== "direct_link"}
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

    {#if searchingSources}
      <div class="card-surface flex items-center justify-between gap-3 px-4 py-3">
        <LatticeLoader
          size="xs"
          label={sourceSearchTotal > 0
            ? t.sourcesSearchProgress(sourceSearchDone, sourceSearchTotal)
            : `${t.sourcesSearchBtn}...`}
          inline
        />
        <button
          type="button"
          use:pressable
          onclick={cancelActiveWork}
          class="btn-secondary press-spring h-8 rounded-[10px] px-3 text-[12px]"
        >
          {t.cancel}
        </button>
      </div>
    {:else if sourceSearchQuery !== trimmedQuery}
      <button
        type="button"
        use:pressable
        onclick={() => void runKeywordSourceSearch(trimmedQuery)}
        class="card-surface press-spring flex min-h-[50px] w-full items-center justify-between gap-3 px-4 py-3 text-left"
      >
        <span class="flex min-w-0 items-center gap-2.5">
          <Globe size={16} class="shrink-0" style="color: var(--text-muted);" />
          <span class="truncate text-[13.5px] font-semibold" style="color: var(--text);">
            {t.sourcesSearchBtn} "{trimmedQuery}" ({t.navSources})
          </span>
        </span>
        <Search size={15} class="shrink-0" style="color: var(--text-muted);" />
      </button>
    {/if}

    {#if nonEmptySourceGroups.length > 0}
      <div class="flex flex-col gap-3.5">
        {#each nonEmptySourceGroups as group (group.source.id)}
          <section class="flex flex-col gap-2">
            <div class="section-heading flex items-center justify-between gap-2 px-1 text-[12px] font-bold tracking-wide uppercase">
              <span class="truncate">{group.source.displayName}</span>
              <span class="shrink-0 tabular-nums">{group.entries.length}</span>
            </div>
            <div class="card-surface overflow-hidden">
              {#each group.entries.slice(0, 12) as entry, idx (entry.url)}
                {@const coverKey = `${group.source.id}:${entry.url}`}
                {#if idx > 0}
                  <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>
                {/if}
                <button
                  type="button"
                  use:pressable
                  onclick={() => openSourceCatalogEntry(entry, group.source.displayName)}
                  class="press-spring flex min-h-[60px] w-full items-center gap-3 px-3.5 py-2.5 text-left"
                >
                  <div
                    class="flex h-12 w-9 shrink-0 items-center justify-center overflow-hidden rounded-[8px]"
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
                      <BookOpen size={14} />
                    {/if}
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="truncate text-[14px] font-bold" style="color: var(--text);">
                      {entry.title}
                    </div>
                    {#if entry.latestChapter}
                      <div class="truncate text-[11.5px]" style="color: var(--text-muted);">
                        {entry.latestChapter}
                      </div>
                    {/if}
                  </div>
                </button>
              {/each}
            </div>
          </section>
        {/each}
      </div>
    {:else if !searchingSources && sourceSearchQuery === trimmedQuery && localMatches.length === 0}
      <div class="card-surface px-4 py-6 text-center text-[13px] font-medium" style="color: var(--text-muted);">
        {t.sourcesSearchEmpty}
      </div>
    {/if}
  {/if}
</div>

<CoverZoomModal
  open={zoomOpen}
  coverToken={foundManga?.coverToken ?? null}
  title={foundManga?.title ?? ""}
  onClose={() => {
    zoomOpen = false;
  }}
/>
