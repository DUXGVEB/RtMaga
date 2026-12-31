<script lang="ts">
  import {
    ArrowRight,
    Check,
    ClipboardPaste,
    Compass,
    ExternalLink,
    Globe,
    Trash2,
    X,
  } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../lib/api";
  import { readClipboardTextSafe } from "../lib/clipboardPaste";
  import EmptyStateCard from "../lib/components/EmptyStateCard.svelte";
  import ExtensionHistoryPanel from "../lib/components/ExtensionHistoryPanel.svelte";
  import ExtensionSourcePickerModal from "../lib/components/ExtensionSourcePickerModal.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import SortBar from "../lib/components/SortBar.svelte";
  import { popoverPop, pressable } from "../lib/motion";
  import { fetchFailureStore } from "../lib/stores/fetchFailure.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import {
    classifySourceBarRoute,
    extractSharedUrl,
    unwrapEmbeddedExtensionUrl,
  } from "../lib/urlInput";
  import type {
    ExtensionHistoryItemView,
    ExtensionUrlPreview,
    ExtractedExtensionSourceView,
    ImportExtensionSourcesResult,
    LibrarySortField,
    SavedSourceView,
    SortDirection,
  } from "../lib/types";

  let { initialQuery = "" }: { initialQuery?: string } = $props();

  let urlValue = $state("");
  let inputEl = $state<HTMLInputElement | null>(null);
  let submitting = $state(false);
  let pasting = $state(false);
  let loading = $state(!libraryCache.sourcesLoaded["main_only"]);
  let sortField = $state<LibrarySortField>("added");
  let sortDir = $state<SortDirection>("desc");
  let failedIcons = $state<Record<number, boolean>>({});
  let confirmDeleteId = $state<number | null>(null);
  let deletingId = $state<number | null>(null);
  let extensionHistory = $state<ExtensionHistoryItemView[]>([]);
  let activePreview = $state<ExtensionUrlPreview | null>(null);
  let historyBusyId = $state<number | null>(null);
  let refreshingPreview = $state(false);

  const t = $derived(settingsStore.t);
  const hasInput = $derived(urlValue.trim().length > 0);
  const rawSources = $derived(libraryCache.sourcesByScope["main_only"] ?? []);

  const sources = $derived.by(() => {
    const list = [...rawSources];
    const dir = sortDir === "asc" ? 1 : -1;
    list.sort((a, b) => {
      if (sortField === "title") {
        return a.displayName.localeCompare(b.displayName, undefined, { sensitivity: "base" });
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

  async function loadExtensionHistory() {
    try {
      extensionHistory = await api.listExtensionUrlHistory();
    } catch {
    }
  }

  let lastRefreshSeq = -1;

  onMount(() => {
    lastRefreshSeq = router.transitionSeq;
    if (initialQuery) {
      urlValue = initialQuery;
    }
    void loadSources(!libraryCache.sourcesLoaded["main_only"]);
    void loadExtensionHistory();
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
      void loadExtensionHistory();
    }
  });

  function extractPastedSourceCandidate(raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed) return "";
    return unwrapEmbeddedExtensionUrl(trimmed) ?? extractSharedUrl(trimmed) ?? trimmed;
  }

  async function submitUrl(overrideRaw?: string) {
    const raw = (overrideRaw ?? urlValue).trim();
    if (!raw) {
      inputEl?.focus();
      return;
    }
    if (submitting) return;
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    const routed = classifySourceBarRoute(raw);
    if (routed.route === "invalid" || !routed.url) {
      toasts.push(t.errInvalidUrlTitle, "error", 2800);
      inputEl?.focus();
      return;
    }
    if (routed.route === "unsupported_binary_package") {
      toasts.push(t.extUrlBinaryUnsupported, "error", 3600);
      return;
    }
    submitting = true;
    try {
      const targetUrl = routed.url;
      if (routed.route === "direct_content") {
        const res = await api.importMangaFromUrl(targetUrl);
        urlValue = "";
        libraryCache.invalidateSources();
        libraryCache.setMangaDetail(res.manga);
        router.goManga(res.manga.id);
      } else if (routed.route === "source_site") {
        const added = await api.addSavedSource(targetUrl, undefined, "force_main");
        urlValue = "";
        libraryCache.invalidateSources();
        await loadSources(false);
        toasts.push(added.displayName, "success", 2000);
      } else {
        const outcome = await api.submitSourceOrExtensionUrl(targetUrl, "force_main");
        urlValue = "";
        if (outcome.kind === "savedSource") {
          libraryCache.invalidateSources();
          await loadSources(false);
          toasts.push(outcome.source.displayName, "success", 2000);
        } else {
          activePreview = outcome.preview;
          void loadExtensionHistory();
        }
      }
    } catch (err) {
      const targetUrl = routed.url;
      const handled = fetchFailureStore.handleSourceError(
        err,
        targetUrl,
        () => {
          urlValue = targetUrl;
          void submitUrl();
        },
        { explicitRetry: true }
      );
      if (!handled) {
        toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 4000);
      }
    } finally {
      submitting = false;
    }
  }

  function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    void submitUrl();
  }

  function handleNativePaste(e: ClipboardEvent) {
    if (submitting) return;
    const pasted = e.clipboardData?.getData("text")?.trim() ?? "";
    if (!pasted) return;
    const candidate = extractPastedSourceCandidate(pasted);
    if (classifySourceBarRoute(candidate).route !== "invalid") {
      e.preventDefault();
      urlValue = candidate;
      void submitUrl(candidate);
    }
  }

  function handleInput(e: Event) {
    if (submitting) return;
    if (e instanceof InputEvent && e.inputType === "insertFromPaste") {
      const candidate = extractPastedSourceCandidate(urlValue);
      if (classifySourceBarRoute(candidate).route !== "invalid") {
        urlValue = candidate;
        void submitUrl(candidate);
      }
    }
  }

  function clearInput() {
    urlValue = "";
    inputEl?.focus();
  }

  async function pasteFromClipboard() {
    if (pasting || submitting) return;
    pasting = true;
    try {
      const res = await readClipboardTextSafe();
      if (res.ok) {
        const next = extractPastedSourceCandidate(res.text);
        urlValue = next;
        void submitUrl(next);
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

  async function openHistoryEntry(
    item: ExtensionHistoryItemView,
    mode: "cached" | "refresh",
  ) {
    if (historyBusyId !== null) return;
    historyBusyId = item.id;
    try {
      const preview = await api.openExtensionUrlHistory(item.id, mode);
      activePreview = preview;
      if (mode === "refresh") {
        void loadExtensionHistory();
      }
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3800);
    } finally {
      historyBusyId = null;
    }
  }

  async function refreshActivePreview() {
    if (!activePreview || refreshingPreview) return;
    refreshingPreview = true;
    try {
      activePreview = await api.openExtensionUrlHistory(activePreview.historyId, "refresh");
      void loadExtensionHistory();
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3800);
    } finally {
      refreshingPreview = false;
    }
  }

  async function deleteHistoryEntry(item: ExtensionHistoryItemView) {
    if (historyBusyId !== null) return;
    historyBusyId = item.id;
    try {
      await api.deleteExtensionUrlHistory(item.id);
      if (activePreview?.historyId === item.id) {
        activePreview = null;
      }
      await loadExtensionHistory();
      toasts.push(t.extUrlHistoryDeletedToast, "info", 2200);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3600);
    } finally {
      historyBusyId = null;
    }
  }

  async function handleExtensionSourcesImported(result: ImportExtensionSourcesResult) {
    activePreview = null;
    libraryCache.invalidateSources();
    await loadSources(false);
    const suppCount = result.sources.filter((s) => s.isSupplemental).length;
    if (result.addedCount === 1 && result.sources[0]) {
      toasts.push(
        t.sourcesAddedToast(result.sources[0].displayName, result.sources[0].isSupplemental),
        "success",
        3200,
      );
    } else if (suppCount > 0 && suppCount === result.addedCount) {
      toasts.push(
        `${t.extUrlImportedToast(result.addedCount)} (${t.suppSourcesTitle})`,
        "success",
        3600,
      );
    } else {
      toasts.push(t.extUrlImportedToast(result.addedCount), "success", 2800);
    }
  }

  function browseExtensionSource(item: ExtractedExtensionSourceView) {
    activePreview = null;
    router.goBrowse(item.baseUrl, undefined, false);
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

  <form
    novalidate
    onsubmit={handleSubmit}
    class="url-input-surface flex h-[50px] items-center gap-1.5 rounded-[16px] pl-3.5 pr-1.5"
  >
    <input
      bind:this={inputEl}
      type="url"
      inputmode="url"
      enterkeyhint="go"
      bind:value={urlValue}
      oninput={handleInput}
      onpaste={handleNativePaste}
      placeholder="URL"
      autocomplete="off"
      autocorrect="off"
      autocapitalize="none"
      spellcheck={false}
      disabled={submitting}
      aria-label="URL"
      class="min-w-0 flex-1 bg-transparent text-[14px] font-medium outline-none placeholder:text-[var(--text-subtle)]"
      style="color: var(--text);"
    />
    {#if hasInput}
      <button
        type="button"
        use:pressable
        disabled={submitting}
        onclick={clearInput}
        aria-label={t.cancel}
        class="press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-full disabled:opacity-50"
        style="color: var(--text-muted);"
      >
        <X size={17} strokeWidth={2.1} />
      </button>
    {:else}
      <button
        type="button"
        use:pressable
        disabled={pasting || submitting}
        onclick={() => void pasteFromClipboard()}
        aria-label={t.pasteUrlBtn}
        class="press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-[11px] border disabled:opacity-60"
        style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
      >
        <ClipboardPaste size={17} strokeWidth={1.9} />
      </button>
    {/if}
    <button
      type="submit"
      use:pressable
      disabled={submitting}
      aria-label={t.sourcesAddBtn}
      class="{hasInput ? 'btn-primary' : 'btn-secondary'} press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-[11px] disabled:opacity-60"
    >
      {#if submitting}
        <LatticeLoader size="xs" tone="inherit" />
      {:else}
        <ArrowRight size={17} strokeWidth={2.2} />
      {/if}
    </button>
  </form>

  <ExtensionHistoryPanel
    items={extensionHistory}
    busyId={historyBusyId}
    onOpen={(item) => void openHistoryEntry(item, "cached")}
    onRefresh={(item) => void openHistoryEntry(item, "refresh")}
    onDelete={(item) => void deleteHistoryEntry(item)}
  />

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

{#if activePreview}
  <ExtensionSourcePickerModal
    preview={activePreview}
    refreshing={refreshingPreview}
    onClose={() => {
      activePreview = null;
    }}
    onRefresh={() => void refreshActivePreview()}
    onBrowse={(item) => browseExtensionSource(item)}
    onImported={(res) => void handleExtensionSourcesImported(res)}
  />
{/if}
