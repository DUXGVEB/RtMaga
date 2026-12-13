<script lang="ts">
  import { BookOpen, Eye, EyeOff, RotateCcw, Trash2 } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { imgProxyUrl } from "../../api";
  import type { FullDictionary } from "../../i18n";
  import { flipDuration, itemExit, popoverPop, pressable, viewReveal } from "../../motion";
  import type {
    CacheInfo,
    CacheMangaStats,
    CacheSourceStats,
    HiddenMangaView,
    Settings,
    SettingsSection,
  } from "../../types";
  import CbzDropZone from "../CbzDropZone.svelte";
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
</script>

<div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <RtmagaBackupPanel onImported={onBackupImported} />

  <SettingGroup id="settings-local-import" title={t.importMangaBtn} flush={false}>
    <CbzDropZone {onBackupImported} />
  </SettingGroup>

  <SettingGroup id="settings-cache" title={t.cacheSection}>
    {#snippet headerAction()}
      {#if confirmingClearAllCache}
        <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex items-center gap-1.5">
          <button
            type="button"
            use:pressable
            onclick={() => {
              confirmingClearAllCache = false;
              onClearAllCache();
            }}
            disabled={clearingCache}
            class="btn-destructive-text press-spring h-8 rounded-[10px] px-2.5 text-[12px]"
          >
            {clearingCache ? t.clearing : t.confirmClear}
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => {
              confirmingClearAllCache = false;
            }}
            class="btn-secondary press-spring h-8 rounded-[10px] px-2.5 text-[12px]"
          >
            {t.cancel}
          </button>
        </div>
      {:else}
        <button
          type="button"
          use:pressable
          onclick={() => {
            confirmingClearAllCache = true;
          }}
          disabled={clearingCache}
          class="btn-destructive-text press-spring h-8 rounded-[10px] px-2.5 text-[12px]"
        >
          <Trash2 size={13} />
          <span>{clearingCache ? t.clearing : t.clearCache}</span>
        </button>
      {/if}

      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("cache")}
        disabled={resettingSection === "cache"}
        class="setting-icon-btn press-spring"
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <div class="flex flex-col gap-3 p-4">
      <div class="flex flex-wrap items-baseline justify-between gap-2 text-[12px]">
        <span class="font-bold" style="color: var(--text);">
          {#if cache}
            {t.cacheUsageDesc(formatBytes(cache.bytes), cache.files)}
          {:else}
            {t.calculating}
          {/if}
        </span>
        <span style="color: var(--text-muted);">{t.maxCacheLabel(s.cache.maxMb)}</span>
      </div>

      <div class="h-2 w-full overflow-hidden rounded-full" style="background-color: var(--icon-tile);">
        <div
          class="h-full w-full origin-left rounded-full transition-transform duration-300"
          style="transform: scaleX({Math.max(0, Math.min(1, cacheUsagePercent / 100))}); background-color: var(--primary-fill);"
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

    <div class="flex flex-col gap-3 p-4">
      <div class="flex flex-wrap items-center gap-1.5" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={storageSubTab === "source"}
          use:pressable
          onclick={() => (storageSubTab = "source")}
          class="setting-chip press-spring"
          class:setting-chip-active={storageSubTab === "source"}
        >
          {t.settingsBySourceTabLabel(cacheBySource.length)}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={storageSubTab === "manga"}
          use:pressable
          onclick={() => (storageSubTab = "manga")}
          class="setting-chip press-spring"
          class:setting-chip-active={storageSubTab === "manga"}
        >
          {t.settingsByMangaTabLabel(cacheByManga.length)}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={storageSubTab === "hidden"}
          use:pressable
          onclick={() => (storageSubTab = "hidden")}
          class="setting-chip press-spring inline-flex items-center gap-1.5"
          class:setting-chip-active={storageSubTab === "hidden"}
        >
          <EyeOff size={12} />
          <span>{t.settingsHiddenTabLabel(hiddenManga.length)}</span>
        </button>
      </div>

      {#if storageSubTab === "source"}
        <div in:viewReveal|local={{ duration: 150, y: 4 }}>
          {#if cacheBySource.length === 0}
            <div class="empty-box">{t.cacheUsageDesc("0 B", 0)}</div>
          {:else}
            <div class="flex flex-col gap-2">
              {#each cacheBySource as item (item.site)}
                {@const scopeKey = `site:${item.site}`}
                <div
                  animate:flip={{ duration: flipDuration(170, cacheBySource.length) }}
                  out:itemExit|local
                  class="list-row"
                >
                  <div class="min-w-0">
                    <div class="truncate text-[13px] font-bold">{item.site}</div>
                    <div class="text-[11px]" style="color: var(--text-muted);">
                      {t.cacheUsageDesc(formatBytes(item.bytes), item.files)}
                    </div>
                  </div>
                  {#if confirmingScopeKey === scopeKey}
                    <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        disabled={clearingScopeKey === scopeKey}
                        onclick={() => {
                          confirmingScopeKey = null;
                          onClearSourceCache(item.site);
                        }}
                        class="btn-destructive-text h-8 rounded-[10px] px-2.5 text-[12px]"
                      >
                        {t.confirmClear}
                      </button>
                      <button
                        type="button"
                        onclick={() => (confirmingScopeKey = null)}
                        class="btn-secondary h-8 rounded-[10px] px-2.5 text-[12px]"
                      >
                        {t.cancel}
                      </button>
                    </div>
                  {:else}
                    <button
                      type="button"
                      onclick={() => (confirmingScopeKey = scopeKey)}
                      class="btn-destructive-text h-8 shrink-0 rounded-[10px] px-2.5 text-[12px]"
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
            <div class="flex flex-col gap-2">
              {#each cacheByManga as item (item.mangaId)}
                {@const scopeKey = `manga:${item.mangaId}`}
                <div
                  animate:flip={{ duration: flipDuration(170, cacheByManga.length) }}
                  out:itemExit|local
                  class="list-row"
                >
                  <div class="min-w-0">
                    <div class="truncate text-[13px] font-bold">{item.title}</div>
                    <div class="text-[11px]" style="color: var(--text-muted);">
                      {item.site} · {t.cacheUsageDesc(formatBytes(item.bytes), item.files)}
                    </div>
                  </div>
                  {#if confirmingScopeKey === scopeKey}
                    <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        disabled={clearingScopeKey === scopeKey}
                        onclick={() => {
                          confirmingScopeKey = null;
                          onClearMangaCache(item);
                        }}
                        class="btn-destructive-text h-8 rounded-[10px] px-2.5 text-[12px]"
                      >
                        {t.confirmClear}
                      </button>
                      <button
                        type="button"
                        onclick={() => (confirmingScopeKey = null)}
                        class="btn-secondary h-8 rounded-[10px] px-2.5 text-[12px]"
                      >
                        {t.cancel}
                      </button>
                    </div>
                  {:else}
                    <button
                      type="button"
                      onclick={() => (confirmingScopeKey = scopeKey)}
                      class="btn-destructive-text h-8 shrink-0 rounded-[10px] px-2.5 text-[12px]"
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
            <div class="flex flex-col gap-2">
              {#each hiddenManga as item (item.id)}
                <div
                  animate:flip={{ duration: flipDuration(170, hiddenManga.length) }}
                  out:itemExit|local
                  class="list-row"
                >
                  <button
                    type="button"
                    use:pressable
                    onclick={(e) => onOpenHiddenManga(item, e.currentTarget)}
                    class="press-spring flex min-w-0 flex-1 items-center gap-2.5 text-left"
                  >
                    <div
                      data-hidden-cover
                      class="flex h-11 w-8 shrink-0 items-center justify-center overflow-hidden rounded-[8px]"
                      style="background-color: var(--icon-tile); color: var(--text-muted);"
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
                        <BookOpen size={13} />
                      {/if}
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-[13px] font-bold">{item.title}</div>
                      <div class="truncate text-[11px]" style="color: var(--text-muted);">
                        {item.site}{item.latestChapterName ? ` · ${item.latestChapterName}` : ""}
                      </div>
                    </div>
                  </button>

                  <div class="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      use:pressable
                      onclick={() => onUnhideManga(item)}
                      class="btn-secondary press-spring h-8 rounded-[10px] px-2.5 text-[12px]"
                    >
                      <Eye size={13} />
                      <span>{t.unhideMangaBtn}</span>
                    </button>
                    <button
                      type="button"
                      use:pressable
                      onclick={() => onRequestDeleteHidden(item)}
                      class="setting-icon-btn press-spring"
                      style="color: var(--red-text);"
                      aria-label={t.deleteMangaBtn}
                    >
                      <Trash2 size={13} />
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
    min-height: 34px;
    padding: 4px 12px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-chip-active {
    border-color: var(--primary-fill);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .setting-icon-btn {
    display: inline-flex;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--chip-bg);
    color: var(--text);
    cursor: pointer;
  }

  .setting-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .list-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 14px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
  }

  .empty-box {
    border-radius: 14px;
    border: 1px solid var(--border);
    padding: 20px 16px;
    text-align: center;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-muted);
  }
</style>
