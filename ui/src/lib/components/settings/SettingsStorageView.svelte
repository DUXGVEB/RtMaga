<script lang="ts">
  import { BookOpen, Eye, RotateCcw, Trash2 } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { imgProxyUrl } from "../../api";
  import type { FullDictionary } from "../../i18n";
  import { flipDuration, itemExit, popoverPop, pressable } from "../../motion";
  import { formatSiteLabel } from "../../siteLabel";
  import type {
    CacheInfo,
    CacheMangaStats,
    CacheSourceStats,
    HiddenMangaView,
    Settings,
    SettingsSection,
  } from "../../types";
  import CbzDropZone from "../CbzDropZone.svelte";
  import RangeSlider from "../RangeSlider.svelte";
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
    purgingPageCache: boolean;
    clearingScopeKey: string | null;
    resettingSection: SettingsSection | null;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
    onBackupImported: () => void;
    onClearAllCache: () => void;
    onPurgeAllPageCache: () => void;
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
    purgingPageCache,
    clearingScopeKey,
    resettingSection,
    onPatch,
    onResetSection,
    onBackupImported,
    onClearAllCache,
    onPurgeAllPageCache,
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
</script><div class="flex flex-col gap-5">
  <RtmagaBackupPanel onImported={onBackupImported} />

  <SettingGroup id="settings-local-import" title={t.importMangaBtn} flush={false}>
    <CbzDropZone {onBackupImported} inlineButtons />
  </SettingGroup>

  <SettingGroup id="settings-cache" title={t.cacheSection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("cache")}
        disabled={resettingSection === "cache"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <div class="flex flex-col gap-3 p-4">
      <div class="one-handed-split-row flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-col gap-0.5 text-[12px]">
          <span class="font-bold" style="color: var(--text);">
            {#if cache}
              {t.cacheUsageDesc(formatBytes(cache.bytes), cache.files)}
            {:else}
              {t.calculating}
            {/if}
          </span>
          <span style="color: var(--text-muted);">{t.maxCacheLabel(s.cache.maxMb)}</span>
        </div>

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
          <div class="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              use:pressable
              onclick={onPurgeAllPageCache}
              disabled={purgingPageCache || clearingCache || (cache !== null && cache.files === 0)}
              class="setting-btn press-spring"
            >
              <span>{purgingPageCache ? t.clearing : t.clearPageCacheBtn}</span>
            </button>
            <button
              type="button"
              use:pressable
              onclick={() => {
                confirmingClearAllCache = true;
              }}
              disabled={clearingCache || purgingPageCache || (cache !== null && cache.files === 0)}
              class="btn-destructive-text press-spring h-8 rounded-[10px] px-2.5 text-[12px] disabled:opacity-45"
            >
              <Trash2 size={13} />
              <span>{clearingCache ? t.clearing : t.clearCache}</span>
            </button>
          </div>
        {/if}
      </div>

      <div class="h-2 w-full overflow-hidden rounded-full" style="background-color: var(--icon-tile);">
        <div
          class="h-full w-full origin-left rounded-full transition-transform duration-300"
          style="transform: scaleX({Math.max(0, Math.min(1, cacheUsagePercent / 100))}); background-color: var(--primary-fill);"
        ></div>
      </div>

      <div class="flex items-center gap-3">
        <span class="text-[11px]" style="color: var(--text-muted);">64 MB</span>
        <RangeSlider
          min={64}
          max={2048}
          step={64}
          value={s.cache.maxMb}
          ariaLabel={t.maxCacheLabel(s.cache.maxMb)}
          onInput={(v) => onPatch((d) => (d.cache.maxMb = v), 150)}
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
          onclick={() => {
            storageSubTab = "source";
            confirmingScopeKey = null;
          }}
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
          onclick={() => {
            storageSubTab = "manga";
            confirmingScopeKey = null;
          }}
          class="setting-chip press-spring"
          class:setting-chip-active={storageSubTab === "manga"}
        >
          {t.settingsByMangaTabLabel(cacheByManga.length)}
        </button>
      </div>

      {#if storageSubTab === "source"}
        {#if cacheBySource.length === 0}
          <div class="empty-box">{t.cacheUsageDesc("0 B", 0)}</div>
        {:else}
          <div class="flex flex-col gap-2">
            {#each cacheBySource as item (item.site)}
              {@const scopeKey = `site:${item.site}`}
              {@const confirming = confirmingScopeKey === scopeKey}
              <div
                animate:flip={{ duration: flipDuration(170, cacheBySource.length) }}
                out:itemExit|local
                class="list-row flex-col items-stretch"
              >
                <div class="one-handed-split-row flex items-center justify-between gap-3">
                  <div class="min-w-0 flex-1">
                    <div class="truncate text-[13px] font-bold">{formatSiteLabel(item.site)}</div>
                    <div class="text-[11px]" style="color: var(--text-muted);">
                      {t.cacheUsageDesc(formatBytes(item.bytes), item.files)}
                    </div>
                  </div>
                  {#if !confirming}
                    <button
                      type="button"
                      use:pressable
                      disabled={clearingScopeKey === scopeKey}
                      onclick={() => (confirmingScopeKey = scopeKey)}
                      class="btn-destructive-text press-spring h-8 shrink-0 rounded-[10px] px-2.5 text-[12px] disabled:opacity-45"
                    >
                      {t.clearCache}
                    </button>
                  {/if}
                </div>

                {#if confirming}
                  <div
                    in:popoverPop|local={{ duration: 130, y: 0 }}
                    class="flex items-center justify-end gap-2 border-t pt-2"
                    style="border-color: var(--divider);"
                  >
                    <button
                      type="button"
                      use:pressable
                      onclick={() => (confirmingScopeKey = null)}
                      class="btn-secondary press-spring h-8 rounded-[10px] px-3 text-[12px]"
                    >
                      {t.cancel}
                    </button>
                    <button
                      type="button"
                      use:pressable
                      disabled={clearingScopeKey === scopeKey}
                      onclick={() => {
                        confirmingScopeKey = null;
                        onClearSourceCache(item.site);
                      }}
                      class="btn-destructive-text press-spring h-8 rounded-[10px] px-3 text-[12px] disabled:opacity-45"
                    >
                      {t.confirmClear}
                    </button>
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      {:else}
        {#if cacheByManga.length === 0}
          <div class="empty-box">{t.cacheUsageDesc("0 B", 0)}</div>
        {:else}
          <div class="flex flex-col gap-2">
            {#each cacheByManga as item (item.mangaId)}
              {@const scopeKey = `manga:${item.mangaId}`}
              {@const confirming = confirmingScopeKey === scopeKey}
              <div
                animate:flip={{ duration: flipDuration(170, cacheByManga.length) }}
                out:itemExit|local
                class="list-row flex-col items-stretch"
              >
                <div class="one-handed-split-row flex items-center justify-between gap-3">
                  <div class="min-w-0 flex-1">
                    <div class="truncate text-[13px] font-bold">{item.title}</div>
                    <div class="truncate text-[11px]" style="color: var(--text-muted);">
                      {formatSiteLabel(item.site)} · {t.cacheUsageDesc(formatBytes(item.bytes), item.files)}
                    </div>
                  </div>
                  {#if !confirming}
                    <button
                      type="button"
                      use:pressable
                      disabled={clearingScopeKey === scopeKey}
                      onclick={() => (confirmingScopeKey = scopeKey)}
                      class="btn-destructive-text press-spring h-8 shrink-0 rounded-[10px] px-2.5 text-[12px] disabled:opacity-45"
                    >
                      {t.clearCache}
                    </button>
                  {/if}
                </div>

                {#if confirming}
                  <div
                    in:popoverPop|local={{ duration: 130, y: 0 }}
                    class="flex items-center justify-end gap-2 border-t pt-2"
                    style="border-color: var(--divider);"
                  >
                    <button
                      type="button"
                      use:pressable
                      onclick={() => (confirmingScopeKey = null)}
                      class="btn-secondary press-spring h-8 rounded-[10px] px-3 text-[12px]"
                    >
                      {t.cancel}
                    </button>
                    <button
                      type="button"
                      use:pressable
                      disabled={clearingScopeKey === scopeKey}
                      onclick={() => {
                        confirmingScopeKey = null;
                        onClearMangaCache(item);
                      }}
                      class="btn-destructive-text press-spring h-8 rounded-[10px] px-3 text-[12px] disabled:opacity-45"
                    >
                      {t.confirmClear}
                    </button>
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      {/if}
    </div>
  </SettingGroup>

  <SettingGroup
    id="settings-hidden-manga"
    title="{t.hiddenMangaSection} ({hiddenManga.length})"
    flush={false}
  >
    <div class="flex flex-col gap-3">
      {#if hiddenManga.length === 0}
        <div class="empty-box">{t.hiddenMangaEmpty}</div>
      {:else}
        <div class="flex flex-col gap-2">
          {#each hiddenManga as item (item.id)}
            <div
              animate:flip={{ duration: flipDuration(170, hiddenManga.length) }}
              out:itemExit|local
              class="list-row one-handed-split-row"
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
                    {formatSiteLabel(item.site)}{item.latestChapterName ? ` · ${item.latestChapterName}` : ""}
                  </div>
                </div>
              </button>

              <div class="flex shrink-0 items-center gap-1.5">
                <button
                  type="button"
                  use:pressable
                  onclick={() => onUnhideManga(item)}
                  class="setting-icon-btn press-spring"
                  aria-label={t.unhideMangaBtn}
                  title={t.unhideMangaBtn}
                >
                  <Eye size={14} />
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
    white-space: nowrap;
    cursor: pointer;
  }

  .setting-chip-active {
    border-color: var(--primary-fill);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .setting-btn {
    display: inline-flex;
    min-height: 32px;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--chip-bg);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-btn:disabled {
    opacity: 0.45;
    cursor: default;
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
    gap: 10px;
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
