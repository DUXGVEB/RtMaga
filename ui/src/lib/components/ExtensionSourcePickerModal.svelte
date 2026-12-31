<script lang="ts">
  import { Check, Compass, Globe, RefreshCw, Search, ShieldAlert, X } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError } from "../api";
  import { adaptiveOverlay, backdropFade, pressable } from "../motion";
  import { bodyPortal } from "../portal";
  import { deviceEnv } from "../stores/deviceEnv.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type {
    ExtensionUrlPreview,
    ExtractedExtensionSourceView,
    ImportExtensionSourcesResult,
    SelectedExtensionSourceInput,
  } from "../types";
  import LatticeLoader from "./LatticeLoader.svelte";

  let {
    preview,
    refreshing = false,
    onClose,
    onRefresh,
    onBrowse,
    onImported,
  }: {
    preview: ExtensionUrlPreview;
    refreshing?: boolean;
    onClose: () => void;
    onRefresh: () => void;
    onBrowse?: (item: ExtractedExtensionSourceView) => void;
    onImported: (result: ImportExtensionSourcesResult) => void;
  } = $props();

  const PAGE_STEP = 60;
  const t = $derived(settingsStore.t);

  let query = $state("");
  let selectedLang = $state("all");
  let nsfwMode = $state<"all" | "safe" | "nsfw">("all");
  let selectedMap = $state<Record<string, boolean>>({});
  let lastHistoryId = $state<number | null>(null);
  let visibleLimit = $state(PAGE_STEP);
  let saving = $state(false);

  const availableLangs = $derived.by(() => {
    const langs = new Set<string>();
    for (const item of preview.sources) {
      if (item.lang && item.lang !== "all") {
        langs.add(item.lang);
      }
    }
    return [...langs].sort((a, b) => a.localeCompare(b));
  });

  const filteredSources = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return preview.sources.filter((item) => {
      if (selectedLang !== "all" && item.lang !== selectedLang) return false;
      if (nsfwMode === "safe" && item.isNsfw) return false;
      if (nsfwMode === "nsfw" && !item.isNsfw) return false;
      if (!q) return true;
      return (
        item.displayName.toLowerCase().includes(q) ||
        item.host.toLowerCase().includes(q) ||
        item.baseUrl.toLowerCase().includes(q)
      );
    });
  });

  const visibleSources = $derived(filteredSources.slice(0, visibleLimit));
  const hasMore = $derived(filteredSources.length > visibleLimit);

  const selectedEntries = $derived.by((): SelectedExtensionSourceInput[] => {
    const out: SelectedExtensionSourceInput[] = [];
    for (const item of preview.sources) {
      if (!item.alreadySaved && selectedMap[item.baseUrl]) {
        out.push({
          baseUrl: item.baseUrl,
          displayName: item.displayName,
          isNsfw: item.isNsfw,
          iconUrl: item.iconUrl,
        });
      }
    }
    return out;
  });

  $effect(() => {
    const id = preview.historyId;
    if (lastHistoryId !== null && lastHistoryId !== id) {
      selectedMap = {};
    }
    lastHistoryId = id;
  });

  $effect(() => {
    const _q = query;
    const _l = selectedLang;
    const _n = nsfwMode;
    void _q;
    void _l;
    void _n;
    visibleLimit = PAGE_STEP;
  });

  onMount(() => {
    const unregister = router.registerBackInterceptor(() => {
      if (!saving) {
        onClose();
      }
      return true;
    });
    return unregister;
  });

  function toggleItem(item: ExtractedExtensionSourceView) {
    if (item.alreadySaved || saving) return;
    selectedMap = {
      ...selectedMap,
      [item.baseUrl]: !selectedMap[item.baseUrl],
    };
  }

  function selectAllVisible() {
    if (saving) return;
    const next = { ...selectedMap };
    for (const item of visibleSources) {
      if (!item.alreadySaved) {
        next[item.baseUrl] = true;
      }
    }
    selectedMap = next;
  }

  function clearSelection() {
    if (saving) return;
    selectedMap = {};
  }

  async function submitSelected() {
    if (saving || selectedEntries.length === 0) return;
    saving = true;
    try {
      const result = await api.importSelectedExtensionSources(selectedEntries);
      onImported(result);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3800);
    } finally {
      saving = false;
    }
  }
</script>

<div
  use:bodyPortal
  transition:backdropFade|local={{ duration: 150 }}
  class="modal-backdrop fixed inset-0 z-50 flex items-end justify-center sm:items-center sm:p-4"
  role="dialog"
  aria-modal="true"
  aria-label={t.extUrlPickerTitle}
>
  <button
    type="button"
    aria-label={t.cancel}
    class="absolute inset-0 cursor-default"
    onclick={() => {
      if (!saving) onClose();
    }}
  ></button>

  <div
    transition:adaptiveOverlay|local={{ isMobile: deviceEnv.isMobile }}
    class="card-surface relative z-10 flex max-h-[86dvh] w-full max-w-xl flex-col overflow-hidden rounded-t-[24px] sm:rounded-[22px]"
    style="padding-bottom: max(12px, var(--safe-bottom));"
  >
    <div class="flex items-center justify-between gap-2 border-b px-4 py-3" style="border-color: var(--divider);">
      <div class="min-w-0 flex-1">
        <div class="truncate text-[15px] font-bold" style="color: var(--text);">
          {preview.label}
        </div>
        <div class="truncate text-[11.5px]" style="color: var(--text-muted);">
          {t.extUrlSourceCountLabel(preview.sources.length)}
        </div>
      </div>

      <button
        type="button"
        use:pressable
        disabled={refreshing || saving}
        onclick={onRefresh}
        aria-label={t.extUrlRefreshBtn}
        class="btn-secondary press-spring inline-flex h-[34px] w-[34px] shrink-0 items-center justify-center rounded-[10px] disabled:opacity-50"
      >
        <RefreshCw size={15} class={refreshing ? "animate-spin" : ""} />
      </button>

      <button
        type="button"
        use:pressable
        disabled={saving}
        onclick={onClose}
        aria-label={t.cancel}
        class="btn-secondary press-spring inline-flex h-[34px] w-[34px] shrink-0 items-center justify-center rounded-[10px] disabled:opacity-50"
      >
        <X size={16} />
      </button>
    </div>

    <div class="flex flex-col gap-2 border-b px-4 py-2.5" style="border-color: var(--divider);">
      <div class="inset-field flex h-[38px] items-center gap-2 px-3">
        <Search size={14} class="shrink-0" style="color: var(--text-muted);" />
        <input
          type="text"
          bind:value={query}
          placeholder={t.extUrlSearchPlaceholder}
          autocomplete="off"
          autocapitalize="off"
          spellcheck={false}
          class="min-w-0 flex-1 bg-transparent text-[13px] outline-none placeholder:text-[var(--text-subtle)]"
          style="color: var(--text);"
        />
      </div>

      <div class="flex flex-wrap items-center gap-1.5">
        {#if availableLangs.length > 0}
          <select
            bind:value={selectedLang}
            aria-label={t.extUrlAllLangs}
            class="inset-field h-[32px] rounded-[10px] px-2.5 text-[12px] font-medium outline-none"
            style="color: var(--text);"
          >
            <option value="all">{t.extUrlAllLangs}</option>
            {#each availableLangs as lang (lang)}
              <option value={lang}>{lang.toUpperCase()}</option>
            {/each}
          </select>
        {/if}

        <div class="flex items-center gap-1">
          {#each [["all", t.extUrlFilterAll], ["safe", t.extUrlFilterSafe], ["nsfw", t.extUrlFilterAdult]] as [mode, label] (mode)}
            <button
              type="button"
              use:pressable
              onclick={() => {
                nsfwMode = mode as "all" | "safe" | "nsfw";
              }}
              class="press-spring h-[32px] rounded-[10px] px-2.5 text-[11.5px] font-semibold"
              style={nsfwMode === mode
                ? "background-color: var(--accent); color: var(--accent-fg);"
                : "background-color: var(--surface-inset); color: var(--text-muted);"}
            >
              {label}
            </button>
          {/each}
        </div>
      </div>
    </div>

    <div class="flex-1 overflow-y-auto px-3 py-2">
      {#if visibleSources.length === 0}
        <div class="py-10 text-center text-[13px]" style="color: var(--text-muted);">
          {t.extUrlNoMatchingSources}
        </div>
      {:else}
        <div class="flex flex-col gap-1.5">
          {#each visibleSources as item (item.baseUrl)}
            {@const checked = item.alreadySaved || Boolean(selectedMap[item.baseUrl])}
            <div
              class="flex w-full items-center gap-1.5 rounded-[14px] px-2 py-1.5 transition-colors"
              style={checked
                ? "background-color: var(--surface-inset);"
                : "background-color: transparent;"}
            >
              <button
                type="button"
                use:pressable
                disabled={item.alreadySaved || saving}
                onclick={() => toggleItem(item)}
                class="press-spring flex min-w-0 flex-1 items-center gap-3 rounded-[10px] px-1.5 py-1 text-left disabled:opacity-60"
              >
                <span
                  class="flex h-[20px] w-[20px] shrink-0 items-center justify-center rounded-[6px] border"
                  style={checked
                    ? "background-color: var(--accent); border-color: var(--accent); color: var(--accent-fg);"
                    : "border-color: var(--border); background-color: transparent;"}
                >
                  {#if checked}
                    <Check size={13} strokeWidth={2.6} />
                  {/if}
                </span>

                <span class="icon-tile h-[32px] w-[32px] shrink-0">
                  <Globe size={14} strokeWidth={1.8} style="color: var(--text-muted);" />
                </span>

                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    <span class="truncate text-[13px] font-bold" style="color: var(--text);">
                      {item.displayName}
                    </span>
                    {#if item.lang && item.lang !== "all"}
                      <span class="chip-neutral shrink-0 px-1.5 py-0.5 text-[10px] font-semibold uppercase">
                        {item.lang}
                      </span>
                    {/if}
                    {#if item.isNsfw}
                      <span
                        class="inline-flex shrink-0 items-center gap-0.5 rounded px-1.5 py-0.5 text-[10px] font-semibold"
                        style="background-color: var(--surface-inset); color: var(--text-muted);"
                      >
                        <ShieldAlert size={10} />
                        <span>18+</span>
                      </span>
                    {/if}
                  </div>
                  <div class="truncate text-[11px]" style="color: var(--text-muted);">
                    {item.baseUrl}
                  </div>
                </div>

                {#if item.alreadySaved}
                  <span class="chip-neutral shrink-0 px-2 py-0.5 text-[10.5px] font-semibold">
                    {t.extUrlAlreadyAddedBadge}
                  </span>
                {/if}
              </button>

              {#if onBrowse}
                <button
                  type="button"
                  use:pressable
                  disabled={saving}
                  onclick={() => onBrowse(item)}
                  aria-label={`${t.sourcesBrowseBtn}: ${item.displayName}`}
                  class="btn-secondary press-spring inline-flex h-[34px] w-[34px] shrink-0 items-center justify-center rounded-[10px] disabled:opacity-50"
                >
                  <Compass size={14} strokeWidth={2} />
                </button>
              {/if}
            </div>
          {/each}
        </div>

        {#if hasMore}
          <div class="mt-2 flex justify-center">
            <button
              type="button"
              use:pressable
              onclick={() => {
                visibleLimit += PAGE_STEP;
              }}
              class="btn-secondary press-spring h-[34px] rounded-[12px] px-4 text-[12px] font-semibold"
            >
              {t.extUrlShowMoreBtn(filteredSources.length - visibleLimit)}
            </button>
          </div>
        {/if}
      {/if}
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2 border-t px-4 pt-3" style="border-color: var(--divider);">
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          use:pressable
          disabled={saving || visibleSources.length === 0}
          onclick={selectAllVisible}
          class="btn-secondary press-spring h-[36px] rounded-[12px] px-2.5 text-[11.5px] font-semibold disabled:opacity-45"
        >
          {t.extUrlSelectVisibleBtn}
        </button>
        {#if selectedEntries.length > 0}
          <button
            type="button"
            use:pressable
            disabled={saving}
            onclick={clearSelection}
            class="btn-secondary press-spring h-[36px] rounded-[12px] px-2.5 text-[11.5px] font-semibold disabled:opacity-45"
            style="color: var(--text-muted);"
          >
            {t.extUrlClearSelectionBtn}
          </button>
        {/if}
      </div>

      <button
        type="button"
        use:pressable
        disabled={saving || selectedEntries.length === 0}
        onclick={() => void submitSelected()}
        class="btn-primary press-spring inline-flex h-[38px] items-center justify-center gap-1.5 rounded-[12px] px-4 text-[12.5px] font-bold disabled:opacity-45"
      >
        {#if saving}
          <LatticeLoader size="xs" tone="inherit" inline />
        {/if}
        <span>{t.extUrlAddSelectedBtn(selectedEntries.length)}</span>
      </button>
    </div>
  </div>
</div>
