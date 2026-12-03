<script lang="ts">
  import { BookOpen, Eye, EyeOff, RotateCcw, Trash2 } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { imgProxyUrl } from "../../api";
  import type { FullDictionary } from "../../i18n";
  import { flipDuration, itemExit, popoverPop, viewReveal } from "../../motion";
  import type {
    CacheInfo,
    CacheMangaStats,
    CacheSourceStats,
    HiddenMangaView,
    Settings,
    SettingsSection,
  } from "../../types";
  import RtmagaBackupPanel from "../RtmagaBackupPanel.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import type { SettingsPatchFn, StorageSubTab } from "./types";

  interface Props {
    settings: Settings;
    t: FullDictionary;
    cache: CacheInfo | null;
    cacheBySource: CacheSourceStats[];
    cacheByManga: CacheMangaStats[];
    hiddenManga: HiddenMangaView[];
    storageSubTab: StorageSubTab;
    clearingCache: boolean;
    clearingScopeKey: string | null;
    resettingSection: SettingsSection | null;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
    onBackupImported: () => void;
    onClearAllCache: () => void;
    onClearSourceCache: (site: string) => void;
    onClearMangaCache: (entry: CacheMangaStats) => void;
    onOpenHiddenManga: (item: HiddenMangaView, triggerEl?: HTMLElement | null) => void;
    onUnhideManga: (item: HiddenMangaView) => void;
    onRequestDeleteHidden: (item: HiddenMangaView) => void;
  }

  let {
    settings: s,
    t,
    cache,
    cacheBySource,
    cacheByManga,
    hiddenManga,
    storageSubTab = $bindable<StorageSubTab>("source"),
    clearingCache,
    clearingScopeKey,
    resettingSection,
    onPatch,
    onResetSection,
    onBackupImported,
    onClearAllCache,
    onClearSourceCache,
    onClearMangaCache,
    onOpenHiddenManga,
    onUnhideManga,
    onRequestDeleteHidden,
  }: Props = $props();

  let confirmingClearAllCache = $state(false);
  let confirmingScopeKey = $state<string | null>(null);

  const cacheUsagePercent = $derived.by(() => {
    if (!cache || s.cache.maxMb <= 0) return 0;
    const maxBytes = s.cache.maxMb * 1024 * 1024;
    return Math.min(
      100,
      Math.max(cache.bytes > 0 ? 3 : 0, Math.round((cache.bytes / maxBytes) * 100))
    );
  });

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function handleConfirmClearAll() {
    confirmingClearAllCache = false;
    onClearAllCache();
  }

  function handleConfirmClearSource(site: string) {
    confirmingScopeKey = null;
    onClearSourceCache(site);
  }

  function handleConfirmClearManga(entry: CacheMangaStats) {
    confirmingScopeKey = null;
    onClearMangaCache(entry);
  }
</script>

<div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <RtmagaBackupPanel onImported={onBackupImported} />

  <SettingGroup id="settings-cache" title={t.cacheSection}>
    {#snippet headerAction()}
      {#if confirmingClearAllCache}
        <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={handleConfirmClearAll}
            disabled={clearingCache}
            class="gpu-press min-h-[34px] rounded-lg px-2.5 py-1 text-xs font-semibold text-white"
            style="background-color: var(--danger);"
          >
            {clearingCache ? t.clearing : t.confirmClear}
          </button>
          <button
            type="button"
            onclick={() => {
              confirmingClearAllCache = false;
            }}
            class="setting-btn"
          >
            {t.cancel}
          </button>
        </div>
      {:else}
        <button
          type="button"
          onclick={() => {
            confirmingClearAllCache = true;
          }}
          disabled={clearingCache}
          class="gpu-press inline-flex min-h-[34px] items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium"
          style="border-color: var(--border); background-color: var(--surface-subtle); color: var(--danger);"
        >
          <Trash2 size={13} aria-hidden="true" />
          <span>{clearingCache ? t.clearing : t.clearCache}</span>
        </button>
      {/if}

      <button
        type="button"
        onclick={() => onResetSection("cache")}
        disabled={resettingSection === "cache"}
        class="setting-icon-btn"
        title={t.resetSectionBtn}
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} aria-hidden="true" />
      </button>
    {/snippet}

    <!-- Usage Gauge & Max Limit -->
    <div class="flex flex-col gap-3 p-4">
      <div class="flex flex-wrap items-baseline justify-between gap-2 text-xs">
        <span class="font-semibold" style="color: var(--text);">
          {#if cache}
            {t.cacheUsageDesc(formatBytes(cache.bytes), cache.files)}
          {:else}
            {t.calculating}
          {/if}
        </span>
        <span style="color: var(--text-muted);">{t.maxCacheLabel(s.cache.maxMb)}</span>
      </div>

      <div class="h-2 w-full overflow-hidden rounded-full" style="background-color: var(--border);">
        <div
          class="h-full w-full origin-left rounded-full transition-transform duration-300 ease-out"
          style="transform: scaleX({Math.max(0, Math.min(1, cacheUsagePercent / 100))}); background-color: var(--accent);"
        ></div>
      </div>

      <div class="flex items-center gap-3">
        <span class="text-[11px]" style="color: var(--text-muted);">64 MB</span>
        <input
          type="range"
          min="64"
          max="2048"
          step="64"
          value={s.cache.maxMb}
          aria-label={t.maxCacheLabel(s.cache.maxMb)}
          oninput={(e) => {
            const v = Number(e.currentTarget.value);
            onPatch((d) => (d.cache.maxMb = v), 150);
          }}
          class="min-w-0 flex-1"
        />
        <span class="text-[11px]" style="color: var(--text-muted);">2 GB</span>
      </div>
    </div>

    <!-- Scoped Cache & Hidden Manga Switcher -->
    <div class="flex flex-col gap-3 p-4">
      <div class="flex flex-wrap items-center gap-1.5" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={storageSubTab === "source"}
          onclick={() => (storageSubTab = "source")}
          class="setting-chip"
          class:setting-chip-active={storageSubTab === "source"}
        >
          {t.settingsBySourceTabLabel(cacheBySource.length)}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={storageSubTab === "manga"}
          onclick={() => (storageSubTab = "manga")}
          class="setting-chip"
          class:setting-chip-active={storageSubTab === "manga"}
        >
          {t.settingsByMangaTabLabel(cacheByManga.length)}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={storageSubTab === "hidden"}
          onclick={() => (storageSubTab = "hidden")}
          class="setting-chip inline-flex items-center gap-1.5"
          class:setting-chip-active={storageSubTab === "hidden"}
        >
          <EyeOff size={12} aria-hidden="true" />
          <span>{t.settingsHiddenTabLabel(hiddenManga.length)}</span>
        </button>
      </div>

      {#if storageSubTab === "source"}
        <div in:viewReveal|local={{ duration: 150, y: 4 }}>
          {#if cacheBySource.length === 0}
            <div class="empty-box">{t.cacheUsageDesc("0 B", 0)}</div>
          {:else}
            <div class="storage-list-box">
              {#each cacheBySource as item (item.site)}
                {@const scopeKey = `site:${item.site}`}
                <div
                  animate:flip={{ duration: flipDuration(170, cacheBySource.length) }}
                  out:itemExit|local
                  class="list-row"
                >
                  <div class="min-w-0">
                    <div class="truncate text-xs font-semibold sm:text-sm">{item.site}</div>
                    <div class="text-[11px]" style="color: var(--text-muted);">
                      {t.cacheUsageDesc(formatBytes(item.bytes), item.files)}
                    </div>
                  </div>
                  {#if confirmingScopeKey === scopeKey}
                    <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        disabled={clearingScopeKey === scopeKey}
                        onclick={() => handleConfirmClearSource(item.site)}
                        class="gpu-press rounded-md px-2.5 py-1 text-xs font-semibold text-white"
                        style="background-color: var(--danger);"
                      >
                        {t.confirmClear}
                      </button>
                      <button
                        type="button"
                        onclick={() => (confirmingScopeKey = null)}
                        class="gpu-press rounded-md border px-2 py-1 text-xs"
                        style="border-color: var(--border);"
                      >
                        {t.cancel}
                      </button>
                    </div>
                  {:else}
                    <button
                      type="button"
                      onclick={() => (confirmingScopeKey = scopeKey)}
                      class="gpu-press shrink-0 whitespace-nowrap rounded-lg border px-2.5 py-1 text-xs font-medium"
                      style="border-color: var(--border); color: var(--danger);"
                    >
                      {t.clearCache}
                    </button>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if storageSubTab === "manga"}
        <div in:viewReveal|local={{ duration: 150, y: 4 }}>
          {#if cacheByManga.length === 0}
            <div class="empty-box">{t.cacheUsageDesc("0 B", 0)}</div>
          {:else}
            <div class="storage-list-box">
              {#each cacheByManga as item (item.mangaId)}
                {@const scopeKey = `manga:${item.mangaId}`}
                <div
                  animate:flip={{ duration: flipDuration(170, cacheByManga.length) }}
                  out:itemExit|local
                  class="list-row"
                >
                  <div class="min-w-0">
                    <div class="truncate text-xs font-semibold sm:text-sm">{item.title}</div>
                    <div class="text-[11px]" style="color: var(--text-muted);">
                      {item.site} · {t.cacheUsageDesc(formatBytes(item.bytes), item.files)}
                    </div>
                  </div>
                  {#if confirmingScopeKey === scopeKey}
                    <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        disabled={clearingScopeKey === scopeKey}
                        onclick={() => handleConfirmClearManga(item)}
                        class="gpu-press rounded-md px-2.5 py-1 text-xs font-semibold text-white"
                        style="background-color: var(--danger);"
                      >
                        {t.confirmClear}
                      </button>
                      <button
                        type="button"
                        onclick={() => (confirmingScopeKey = null)}
                        class="gpu-press rounded-md border px-2 py-1 text-xs"
                        style="border-color: var(--border);"
                      >
                        {t.cancel}
                      </button>
                    </div>
                  {:else}
                    <button
                      type="button"
                      onclick={() => (confirmingScopeKey = scopeKey)}
                      class="gpu-press shrink-0 whitespace-nowrap rounded-lg border px-2.5 py-1 text-xs font-medium"
                      style="border-color: var(--border); color: var(--danger);"
                    >
                      {t.clearCache}
                    </button>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        <div in:viewReveal|local={{ duration: 150, y: 4 }}>
          {#if hiddenManga.length === 0}
            <div class="empty-box">{t.hiddenMangaEmpty}</div>
          {:else}
            <div class="storage-list-box">
              {#each hiddenManga as item (item.id)}
                <div
                  animate:flip={{ duration: flipDuration(170, hiddenManga.length) }}
                  out:itemExit|local
                  class="list-row"
                >
                  <button
                    type="button"
                    onclick={(e) => onOpenHiddenManga(item, e.currentTarget)}
                    class="gpu-press group flex min-w-0 flex-1 items-center gap-2.5 rounded-lg py-0.5 text-left"
                  >
                    <div
                      data-hidden-cover
                      class="flex h-11 w-8 shrink-0 items-center justify-center overflow-hidden rounded-md"
                      style="background-color: var(--surface-hover); color: var(--text-muted);"
                    >
                      {#if item.coverToken}
                        <img
                          src={imgProxyUrl(item.coverToken)}
                          alt=""
                          loading="eager"
                          decoding="async"
                          onerror={(e) => {
                            (e.currentTarget as HTMLImageElement).style.display = "none";
                          }}
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <BookOpen size={13} aria-hidden="true" />
                      {/if}
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-xs font-semibold group-hover:underline sm:text-sm">
                        {item.title}
                      </div>
                      <div class="truncate text-[11px]" style="color: var(--text-muted);">
                        {item.site}{item.latestChapterName ? ` · ${item.latestChapterName}` : ""}
                      </div>
                    </div>
                  </button>

                  <div class="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      onclick={() => onUnhideManga(item)}
                      class="gpu-press inline-flex min-h-[34px] items-center gap-1 rounded-lg border px-2.5 py-1 text-xs font-medium"
                      style="border-color: var(--accent); background-color: var(--accent-soft); color: var(--accent);"
                    >
                      <Eye size={13} aria-hidden="true" />
                      <span>{t.unhideMangaBtn}</span>
                    </button>
                    <button
                      type="button"
                      onclick={() => onRequestDeleteHidden(item)}
                      class="setting-icon-btn"
                      style="color: var(--danger);"
                      title={t.deleteMangaBtn}
                      aria-label={t.deleteMangaBtn}
                    >
                      <Trash2 size={13} aria-hidden="true" />
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </SettingGroup>
</div>

<style>
  .setting-chip {
    min-height: 2.1rem;
    padding: 0.3rem 0.7rem;
    border-radius: 0.6rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-chip-active {
    border-color: var(--accent);
    background-color: var(--accent-soft);
    color: var(--accent);
  }

  .setting-btn {
    display: inline-flex;
    min-height: 2.1rem;
    align-items: center;
    gap: 0.35rem;
    padding: 0.35rem 0.7rem;
    border-radius: 0.65rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-icon-btn {
    display: inline-flex;
    width: 2.1rem;
    height: 2.1rem;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 0.6rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text-muted);
    cursor: pointer;
  }

  .setting-icon-btn:hover:not(:disabled) {
    color: var(--text);
    background-color: var(--surface-hover);
  }

  .setting-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .list-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.6rem 0.75rem;
    border-radius: 0.75rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
  }

  .storage-list-box {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  @media (min-width: 768px) and (min-height: 620px) {
    .storage-list-box {
      max-height: 18rem;
      overflow-y: auto;
      overscroll-behavior-y: contain;
    }
  }

  .empty-box {
    border-radius: 0.75rem;
    border: 1px dashed var(--border);
    padding: 1.25rem 1rem;
    text-align: center;
    font-size: 0.75rem;
    color: var(--text-muted);
  }
</style>
