<script lang="ts">
  import { BookOpen, Compass, Eye, Trash2 } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { imgProxyUrl } from "../../api";
  import type { FullDictionary } from "../../i18n";
  import { flipDuration, itemExit, popoverPop, pressable } from "../../motion";
  import { formatSiteLabel } from "../../siteLabel";
  import type {
    HiddenMangaView,
    StorageMangaItemView,
    StorageOverviewView,
    StorageSourceItemView,
  } from "../../types";
  import CbzDropZone from "../CbzDropZone.svelte";
  import RtmagaBackupPanel from "../RtmagaBackupPanel.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import type { StorageSubTab } from "./types";

  interface Props {
    t: FullDictionary;
    overview: StorageOverviewView | null;
    storageManga: StorageMangaItemView[];
    storageSources: StorageSourceItemView[];
    hiddenManga: HiddenMangaView[];
    storageSubTab: StorageSubTab;
    clearingAllScope: StorageSubTab | null;
    clearingScopeKey: string | null;
    onBackupImported: () => void;
    onClearAllManga: () => void;
    onClearAllSources: () => void;
    onDeleteManga: (item: StorageMangaItemView) => void;
    onDeleteSource: (item: StorageSourceItemView) => void;
    onOpenHiddenManga: (item: HiddenMangaView, triggerEl?: HTMLElement | null) => void;
    onUnhideManga: (item: HiddenMangaView) => void;
    onRequestDeleteHidden: (item: HiddenMangaView) => void;
  }

  let {
    t,
    overview,
    storageManga,
    storageSources,
    hiddenManga,
    storageSubTab = $bindable<StorageSubTab>("manga"),
    clearingAllScope,
    clearingScopeKey,
    onBackupImported,
    onClearAllManga,
    onClearAllSources,
    onDeleteManga,
    onDeleteSource,
    onOpenHiddenManga,
    onUnhideManga,
    onRequestDeleteHidden,
  }: Props = $props();

  let confirmingClearAllTab = $state<StorageSubTab | null>(null);
  let confirmingScopeKey = $state<string | null>(null);
  let failedThumbs = $state<Record<string, boolean>>({});

  function markThumbFailed(key: string) {
    if (!failedThumbs[key]) {
      failedThumbs = { ...failedThumbs, [key]: true };
    }
  }

  const activeTabCount = $derived(
    storageSubTab === "manga" ? storageManga.length : storageSources.length
  );

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
</script>

<div class="flex flex-col gap-5">
  <RtmagaBackupPanel onImported={onBackupImported} />

  <SettingGroup id="settings-local-import" title={t.importMangaBtn} flush={false}>
    <CbzDropZone {onBackupImported} inlineButtons />
  </SettingGroup>

  <SettingGroup id="settings-cache" title={t.storageCleanupSection}>
    <div class="flex flex-col gap-3 p-4">
      <div class="one-handed-split-row flex min-w-0 flex-wrap items-center justify-between gap-2">
        <div class="flex min-w-0 flex-1 flex-col gap-0.5 text-[12px]">
          <span class="font-bold" style="color: var(--text);">
            {#if overview}
              {t.storageOverviewDesc(
                formatBytes(overview.totalBytes),
                overview.mangaCount,
                overview.sourceCount
              )}
            {:else}
              {t.calculating}
            {/if}
          </span>
          <span style="color: var(--text-muted);">
            {storageSubTab === "manga"
              ? t.storageCleanupMangaConfirmHint
              : t.storageCleanupSourceConfirmHint}
          </span>
        </div>

        {#if confirmingClearAllTab === storageSubTab}
          <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex items-center gap-1.5">
            <button
              type="button"
              use:pressable
              onclick={() => {
                const target = confirmingClearAllTab;
                confirmingClearAllTab = null;
                if (target === "manga") {
                  onClearAllManga();
                } else if (target === "source") {
                  onClearAllSources();
                }
              }}
              disabled={clearingAllScope !== null}
              class="btn-destructive-text press-spring h-8 rounded-[10px] px-2.5 text-[12px]"
            >
              {clearingAllScope !== null ? t.clearing : t.confirmClear}
            </button>
            <button
              type="button"
              use:pressable
              onclick={() => {
                confirmingClearAllTab = null;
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
              confirmingScopeKey = null;
              confirmingClearAllTab = storageSubTab;
            }}
            disabled={clearingAllScope !== null || activeTabCount === 0}
            class="btn-destructive-text press-spring h-8 rounded-[10px] px-2.5 text-[12px] disabled:opacity-45"
          >
            <Trash2 size={13} />
            <span>
              {clearingAllScope === storageSubTab
                ? t.clearing
                : storageSubTab === "manga"
                  ? t.storageCleanupAllMangaBtn
                  : t.storageCleanupAllSourcesBtn}
            </span>
          </button>
        {/if}
      </div>

      <div class="flex flex-wrap items-center gap-1.5" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={storageSubTab === "manga"}
          use:pressable
          onclick={() => {
            storageSubTab = "manga";
            confirmingScopeKey = null;
            confirmingClearAllTab = null;
          }}
          class="setting-chip press-spring"
          class:setting-chip-active={storageSubTab === "manga"}
        >
          {t.settingsByMangaTabLabel(storageManga.length)}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={storageSubTab === "source"}
          use:pressable
          onclick={() => {
            storageSubTab = "source";
            confirmingScopeKey = null;
            confirmingClearAllTab = null;
          }}
          class="setting-chip press-spring"
          class:setting-chip-active={storageSubTab === "source"}
        >
          {t.settingsBySourceTabLabel(storageSources.length)}
        </button>
      </div>

      {#if storageSubTab === "manga"}
        {#if storageManga.length === 0}
          <div class="empty-box">{t.storageMangaEmpty}</div>
        {:else}
          <div class="flex min-w-0 flex-col gap-2">
            {#each storageManga as item (item.mangaId)}
              {@const scopeKey = `manga:${item.mangaId}`}
              {@const thumbKey = `m:${item.mangaId}:${item.coverToken ?? ""}`}
              {@const confirming = confirmingScopeKey === scopeKey}
              <div
                animate:flip={{ duration: flipDuration(170, storageManga.length) }}
                out:itemExit|local
                class="list-row-stack"
              >
                <div class="one-handed-split-row flex w-full min-w-0 items-center justify-between gap-3">
                  <div class="flex min-w-0 flex-1 items-center gap-2.5">
                    <div
                      class="flex h-11 w-8 shrink-0 items-center justify-center overflow-hidden rounded-[8px]"
                      style="background-color: var(--icon-tile); color: var(--text-muted);"
                    >
                      {#if item.coverToken && !failedThumbs[thumbKey]}
                        <img
                          src={imgProxyUrl(item.coverToken)}
                          alt=""
                          loading="lazy"
                          decoding="async"
                          onerror={() => markThumbFailed(thumbKey)}
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <BookOpen size={13} />
                      {/if}
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-[13px] font-bold">{item.title}</div>
                      <div class="truncate text-[11px]" style="color: var(--text-muted);">
                        {formatSiteLabel(item.site)}{item.bytes > 0 ? ` · ${formatBytes(item.bytes)}` : ""}
                      </div>
                      {#if item.inHistory || item.bookmarked || item.hidden}
                        <div class="mt-1 flex flex-wrap gap-1">
                          {#if item.inHistory}
                            <span class="badge-pill">{t.storageMangaBadgeHistory}</span>
                          {/if}
                          {#if item.bookmarked}
                            <span class="badge-pill">{t.storageMangaBadgeBookmarked}</span>
                          {/if}
                          {#if item.hidden}
                            <span class="badge-pill">{t.storageMangaBadgeHidden}</span>
                          {/if}
                        </div>
                      {/if}
                    </div>
                  </div>
                  {#if !confirming}
                    <button
                      type="button"
                      use:pressable
                      disabled={clearingScopeKey === scopeKey || clearingAllScope !== null}
                      onclick={() => {
                        confirmingClearAllTab = null;
                        confirmingScopeKey = scopeKey;
                      }}
                      class="btn-destructive-text press-spring h-8 shrink-0 rounded-[10px] px-2.5 text-[12px] disabled:opacity-45"
                    >
                      {t.storageCleanupItemBtn}
                    </button>
                  {/if}
                </div>

                {#if confirming}
                  <div
                    in:popoverPop|local={{ duration: 130, y: 0 }}
                    class="flex flex-wrap items-center justify-between gap-2 border-t pt-2"
                    style="border-color: var(--divider);"
                  >
                    <span class="text-[11px]" style="color: var(--text-muted);">
                      {t.storageCleanupMangaConfirmHint}
                    </span>
                    <div class="flex items-center gap-2">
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
                          onDeleteManga(item);
                        }}
                        class="btn-destructive-text press-spring h-8 rounded-[10px] px-3 text-[12px] disabled:opacity-45"
                      >
                        {t.confirmClear}
                      </button>
                    </div>
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      {:else}
        {#if storageSources.length === 0}
          <div class="empty-box">{t.storageSourcesEmpty}</div>
        {:else}
          <div class="flex min-w-0 flex-col gap-2">
            {#each storageSources as item (item.id)}
              {@const scopeKey = `source:${item.id}`}
              {@const thumbKey = `s:${item.id}:${item.iconToken ?? ""}`}
              {@const confirming = confirmingScopeKey === scopeKey}
              <div
                animate:flip={{ duration: flipDuration(170, storageSources.length) }}
                out:itemExit|local
                class="list-row-stack"
              >
                <div class="one-handed-split-row flex w-full min-w-0 items-center justify-between gap-3">
                  <div class="flex min-w-0 flex-1 items-center gap-2.5">
                    <div
                      class="flex h-9 w-9 shrink-0 items-center justify-center overflow-hidden rounded-[10px]"
                      style="background-color: var(--icon-tile); color: var(--text-muted);"
                    >
                      {#if item.iconToken && !failedThumbs[thumbKey]}
                        <img
                          src={imgProxyUrl(item.iconToken)}
                          alt=""
                          loading="lazy"
                          decoding="async"
                          onerror={() => markThumbFailed(thumbKey)}
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <Compass size={15} />
                      {/if}
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-[13px] font-bold">{item.displayName}</div>
                      <div class="truncate text-[11px]" style="color: var(--text-muted);">
                        {item.baseUrl}{item.mangaCount > 0 ? ` · ${t.storageSourceMangaCount(item.mangaCount)}` : ""}
                      </div>
                    </div>
                  </div>
                  {#if !confirming}
                    <button
                      type="button"
                      use:pressable
                      disabled={clearingScopeKey === scopeKey || clearingAllScope !== null}
                      onclick={() => {
                        confirmingClearAllTab = null;
                        confirmingScopeKey = scopeKey;
                      }}
                      class="btn-destructive-text press-spring h-8 shrink-0 rounded-[10px] px-2.5 text-[12px] disabled:opacity-45"
                    >
                      {t.storageCleanupItemBtn}
                    </button>
                  {/if}
                </div>

                {#if confirming}
                  <div
                    in:popoverPop|local={{ duration: 130, y: 0 }}
                    class="flex flex-wrap items-center justify-between gap-2 border-t pt-2"
                    style="border-color: var(--divider);"
                  >
                    <span class="text-[11px]" style="color: var(--text-muted);">
                      {t.storageCleanupSourceConfirmHint}
                    </span>
                    <div class="flex items-center gap-2">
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
                          onDeleteSource(item);
                        }}
                        class="btn-destructive-text press-spring h-8 rounded-[10px] px-3 text-[12px] disabled:opacity-45"
                      >
                        {t.confirmClear}
                      </button>
                    </div>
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
        <div class="flex min-w-0 flex-col gap-2">
          {#each hiddenManga as item (item.id)}
            {@const thumbKey = `h:${item.id}:${item.coverToken ?? ""}`}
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
                  {#if item.coverToken && !failedThumbs[thumbKey]}
                    <img
                      src={imgProxyUrl(item.coverToken)}
                      alt=""
                      loading="eager"
                      decoding="async"
                      onerror={() => markThumbFailed(thumbKey)}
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

  .list-row,
  .list-row-stack {
    display: flex;
    width: 100%;
    min-width: 0;
    overflow: hidden;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 14px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
  }

  .list-row {
    align-items: center;
    justify-content: space-between;
  }

  .list-row-stack {
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
  }

  .badge-pill {
    display: inline-flex;
    align-items: center;
    padding: 1px 7px;
    border-radius: 999px;
    background-color: var(--chip-bg);
    color: var(--text-muted);
    font-size: 10px;
    font-weight: 600;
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
