<script lang="ts">
  import {
    BookOpen,
    CircleDot,
    HardDrive,
    Shield,
    SlidersHorizontal,
    Wrench,
  } from "lucide-svelte";
  import { onDestroy, onMount, tick } from "svelte";
  import { api, formatAppError } from "../lib/api";
  import GlassDialog from "../lib/components/GlassDialog.svelte";
  import GlassTopBar from "../lib/components/GlassTopBar.svelte";
  import HandPhoneIcon from "../lib/components/HandPhoneIcon.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import SettingsAccessibilityView from "../lib/components/settings/SettingsAccessibilityView.svelte";
  import SettingsFloatingView from "../lib/components/settings/SettingsFloatingView.svelte";
  import SettingsGeneralView from "../lib/components/settings/SettingsGeneralView.svelte";
  import SettingsNetworkView from "../lib/components/settings/SettingsNetworkView.svelte";
  import SettingsReaderView from "../lib/components/settings/SettingsReaderView.svelte";
  import SettingsStorageView from "../lib/components/settings/SettingsStorageView.svelte";
  import SettingsSystemView from "../lib/components/settings/SettingsSystemView.svelte";
  import type {
    SettingsCategoryMeta,
    SettingsPatchFn,
    SettingsTabKey,
    StorageSubTab,
  } from "../lib/components/settings/types";
  import { pressable, viewReveal } from "../lib/motion";
  import { appReleaseStore } from "../lib/stores/appRelease.svelte";
  import { heroTransitionStore } from "../lib/stores/heroTransition.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { notificationsStore } from "../lib/stores/notifications.svelte";
  import {
    router,
    type SettingsRouteSection,
    type SettingsSubTarget,
  } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import { updatesStore } from "../lib/stores/updates.svelte";
  import type {
    CacheInfo,
    CacheMangaStats,
    CacheSourceStats,
    HiddenMangaView,
    NotificationPermissionInfo,
    SettingsSection,
  } from "../lib/types";

  let {
    focusSection,
    subTarget,
  }: {
    focusSection?: SettingsRouteSection;
    subTarget?: SettingsSubTarget;
  } = $props();

  const TAB_ORDER: SettingsTabKey[] = [
    "general",
    "reader",
    "floating",
    "accessibility",
    "network",
    "storage",
    "system",
  ];

  const t = $derived(settingsStore.t);
  const s = $derived(settingsStore.value);

  let activeTab = $state<SettingsTabKey | null>(null);
  let storageSubTab = $state<StorageSubTab>("source");
  let navOrderOpen = $state(false);
  let readerBehaviorOpen = $state(false);
  let floatingPlacementOpen = $state(false);
  let supplementalOpen = $state(false);
  let feedbackOpen = $state(false);
  let diagnosticsOpen = $state(false);

  let cache = $state<CacheInfo | null>(null);
  let cacheBySource = $state<CacheSourceStats[]>([]);
  let cacheByManga = $state<CacheMangaStats[]>([]);
  let hiddenManga = $state<HiddenMangaView[]>([]);
  let clearingCache = $state(false);
  let clearingScopeKey = $state<string | null>(null);
  let resettingSection = $state<SettingsSection | null>(null);
  let showResetAllModal = $state(false);
  let resettingAll = $state(false);
  let pendingDeleteHidden = $state<HiddenMangaView | null>(null);
  let deletingHidden = $state(false);
  let notifPerm = $state<NotificationPermissionInfo>({ granted: true, canRequest: false });

  function mapSectionToTab(sec?: SettingsRouteSection, sub?: SettingsSubTarget): SettingsTabKey | null {
    if (sub === "feedback") return "system";
    if (sub === "supplemental") return "network";
    if (sub === "hidden") return "storage";
    switch (sec) {
      case "appearance":
      case "device":
      case "updates":
        return "general";
      case "reader":
        return "reader";
      case "floating":
        return "floating";
      case "accessibility":
        return "accessibility";
      case "network":
      case "sources":
        return "network";
      case "cache":
        return "storage";
      default:
        return null;
    }
  }

  $effect(() => {
    const mapped = mapSectionToTab(focusSection, subTarget);
    if (mapped) {
      activeTab = mapped;
      if (subTarget === "supplemental") supplementalOpen = true;
      if (subTarget === "feedback") feedbackOpen = true;
      if (subTarget === "hidden") storageSubTab = "hidden";
    }
  });

  $effect(() => {
    router.settingsSubScreenActive = activeTab !== null;
  });

  onDestroy(() => {
    router.settingsSubScreenActive = false;
  });

  $effect(() => {
    if (activeTab === null) return;
    return router.registerBackInterceptor(() => {
      if (showResetAllModal && !resettingAll) {
        showResetAllModal = false;
        return true;
      }
      if (pendingDeleteHidden && !deletingHidden) {
        pendingDeleteHidden = null;
        return true;
      }
      if (activeTab !== null) {
        activeTab = null;
        return true;
      }
      return false;
    });
  });

  const categories = $derived<SettingsCategoryMeta[]>([
    { id: "general", label: t.settingsTabGeneral },
    { id: "reader", label: t.settingsTabReader },
    { id: "floating", label: t.settingsTabFloating },
    { id: "accessibility", label: t.settingsTabAccessibility },
    { id: "network", label: t.settingsTabNetwork },
    { id: "storage", label: t.settingsTabStorage },
    { id: "system", label: t.settingsTabSystem },
  ]);

  const activeCategoryLabel = $derived(
    categories.find((c) => c.id === activeTab)?.label ?? ""
  );

  async function refreshStorageData() {
    const [info, bySrc, byManga, hidden] = await Promise.all([
      api.cacheInfo().catch(() => null),
      api.listCacheBySource().catch(() => []),
      api.listCacheByManga().catch(() => []),
      api.listHiddenManga().catch(() => []),
    ]);
    if (info) cache = info;
    cacheBySource = bySrc;
    cacheByManga = byManga;
    hiddenManga = hidden;
  }

  async function refreshNotifPermission() {
    try {
      notifPerm = await api.checkNotificationPermission();
    } catch {
    }
  }

  onMount(() => {
    void refreshStorageData();
    void refreshNotifPermission();
  });

  const patch: SettingsPatchFn = (mutator, debounceMs = 0) => {
    settingsStore.update(mutator, debounceMs);
  };

  async function handleResetSection(section: SettingsSection) {
    if (resettingSection) return;
    resettingSection = section;
    try {
      await settingsStore.resetSection(section);
    } finally {
      resettingSection = null;
    }
  }

  async function handleConfirmResetAll() {
    if (resettingAll) return;
    resettingAll = true;
    try {
      await settingsStore.resetAll();
      showResetAllModal = false;
    } finally {
      resettingAll = false;
    }
  }

  async function handleRequestNotifPermission() {
    try {
      const res = await api.requestNotificationPermission();
      notifPerm = res;
    } catch {
    }
  }

  async function handleClearAllCache() {
    if (clearingCache) return;
    clearingCache = true;
    try {
      await api.clearImageCache();
      await refreshStorageData();
      toasts.push(t.toastCacheCleared, "success", 2000);
    } catch {
      toasts.push(t.toastCacheClearFailed, "error");
    } finally {
      clearingCache = false;
    }
  }

  async function handleClearSourceCache(site: string) {
    const key = `site:${site}`;
    if (clearingScopeKey) return;
    clearingScopeKey = key;
    try {
      await api.clearCacheBySource(site);
      await refreshStorageData();
      toasts.push(t.toastCacheCleared, "success", 1800);
    } catch {
      toasts.push(t.toastCacheClearFailed, "error");
    } finally {
      clearingScopeKey = null;
    }
  }

  async function handleClearMangaCache(entry: CacheMangaStats) {
    const key = `manga:${entry.mangaId}`;
    if (clearingScopeKey) return;
    clearingScopeKey = key;
    try {
      await api.clearCacheByManga(entry.mangaId);
      await refreshStorageData();
      toasts.push(t.toastCacheCleared, "success", 1800);
    } catch {
      toasts.push(t.toastCacheClearFailed, "error");
    } finally {
      clearingScopeKey = null;
    }
  }

  function handleOpenHiddenManga(item: HiddenMangaView, triggerEl?: HTMLElement | null) {
    libraryCache.setMangaPreview({
      id: item.id,
      title: item.title,
      coverToken: item.coverToken,
      site: item.site,
      isCompleted: false,
      unreadCount: 0,
      bookmarked: false,
    });
    const coverEl = triggerEl?.querySelector<HTMLElement>("[data-hidden-cover]") ?? null;
    heroTransitionStore.captureFromElement(coverEl, item.coverToken, item.id);
    router.stampSettingsLocation("cache", "hidden");
    router.goManga(item.id);
  }

  async function handleUnhideManga(item: HiddenMangaView) {
    try {
      await api.setMangaHidden(item.id, "unhide");
      hiddenManga = hiddenManga.filter((m) => m.id !== item.id);
      libraryCache.invalidate();
      void notificationsStore.refresh();
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    }
  }

  async function handleConfirmDeleteHidden() {
    if (!pendingDeleteHidden || deletingHidden) return;
    deletingHidden = true;
    try {
      const target = pendingDeleteHidden;
      await api.deleteMangaPermanently(target.id);
      hiddenManga = hiddenManga.filter((m) => m.id !== target.id);
      libraryCache.removeMangaEverywhere(target.id);
      void notificationsStore.refresh();
      updatesStore.setNewCountFromHistory(libraryCache.history.filter((it) => it.hasNew).length);
      pendingDeleteHidden = null;
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      deletingHidden = false;
    }
  }

  async function openCategory(id: SettingsTabKey) {
    activeTab = id;
    if (id === "storage") {
      void refreshStorageData();
    }
    await tick();
  }
</script>

{#if activeTab === null}
  <div
    class="flex flex-col gap-4 pt-1"
    style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
  >
    <h1 class="page-title">Setting</h1>

    <nav aria-label="Setting" class="card-surface overflow-hidden">
      {#each TAB_ORDER as tabId, idx (tabId)}
        {@const cat = categories.find((c) => c.id === tabId)!}
        {#if idx > 0}
          <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>
        {/if}
        <button
          type="button"
          use:pressable
          onclick={() => void openCategory(cat.id)}
          class="press-spring flex min-h-[60px] w-full items-center gap-3.5 px-4 py-3 text-left"
        >
          <span class="icon-tile">
            {#if cat.id === "general"}
              <SlidersHorizontal size={17} strokeWidth={1.9} />
            {:else if cat.id === "reader"}
              <BookOpen size={17} strokeWidth={1.9} />
            {:else if cat.id === "floating"}
              <CircleDot size={17} strokeWidth={1.9} />
            {:else if cat.id === "accessibility"}
              <HandPhoneIcon size={17} strokeWidth={1.9} />
            {:else if cat.id === "network"}
              <Shield size={17} strokeWidth={1.9} />
            {:else if cat.id === "storage"}
              <HardDrive size={17} strokeWidth={1.9} />
            {:else}
              <Wrench size={17} strokeWidth={1.9} />
            {/if}
          </span>
          <span class="min-w-0 flex-1 truncate text-[15px] font-semibold" style="color: var(--text);">
            {cat.label}
          </span>
        </button>
      {/each}
    </nav>

    <div class="px-1 text-[13px] font-medium" style="color: var(--text-muted);">
      v{appReleaseStore.currentVersion}
    </div>
  </div>
{:else}
  <div class="flex min-h-full flex-col">
    <GlassTopBar
      title={activeCategoryLabel}
      onBack={() => {
        activeTab = null;
      }}
      backLabel={t.back}
    />

    <div
      in:viewReveal|local={{ duration: 165, y: 6 }}
      class="flex flex-col gap-5 pt-2 pb-10"
      style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
    >
      {#if activeTab === "general"}
        <SettingsGeneralView
          settings={s}
          {t}
          {notifPerm}
          {resettingSection}
          bind:navOrderOpen
          onPatch={patch}
          onResetSection={handleResetSection}
          onRequestNotifPermission={handleRequestNotifPermission}
        />
      {:else if activeTab === "reader"}
        <SettingsReaderView
          settings={s}
          {t}
          {resettingSection}
          bind:behaviorOpen={readerBehaviorOpen}
          onPatch={patch}
          onResetSection={handleResetSection}
          onOpenAccessibility={() => {
            activeTab = "accessibility";
          }}
        />
      {:else if activeTab === "floating"}
        <SettingsFloatingView
          settings={s}
          {t}
          {resettingSection}
          bind:placementOpen={floatingPlacementOpen}
          onPatch={patch}
          onResetSection={handleResetSection}
        />
      {:else if activeTab === "accessibility"}
        <SettingsAccessibilityView
          settings={s}
          {t}
          {resettingSection}
          onPatch={patch}
          onResetSection={handleResetSection}
        />
      {:else if activeTab === "network"}
        <SettingsNetworkView
          settings={s}
          {t}
          {resettingSection}
          bind:supplementalOpen
          onPatch={patch}
          onResetSection={handleResetSection}
        />
      {:else if activeTab === "storage"}
        <SettingsStorageView
          settings={s}
          {t}
          {cache}
          {cacheBySource}
          {cacheByManga}
          {hiddenManga}
          bind:storageSubTab
          {clearingCache}
          {clearingScopeKey}
          {resettingSection}
          onPatch={patch}
          onResetSection={handleResetSection}
          onBackupImported={() => void refreshStorageData()}
          onClearAllCache={handleClearAllCache}
          onClearSourceCache={handleClearSourceCache}
          onClearMangaCache={handleClearMangaCache}
          onOpenHiddenManga={handleOpenHiddenManga}
          onUnhideManga={handleUnhideManga}
          onRequestDeleteHidden={(item) => {
            pendingDeleteHidden = item;
          }}
        />
      {:else if activeTab === "system"}
        <SettingsSystemView
          {t}
          bind:feedbackOpen
          bind:diagnosticsOpen
          onRequestResetAll={() => {
            showResetAllModal = true;
          }}
        />
      {/if}
    </div>
  </div>
{/if}

<GlassDialog
  open={showResetAllModal}
  onClose={() => {
    if (!resettingAll) showResetAllModal = false;
  }}
>
  <h2 class="text-[17px] font-bold" style="color: var(--text);">{t.resetAllConfirmTitle}</h2>
  <p class="mt-2 text-[13px] leading-relaxed" style="color: var(--text-muted);">
    {t.resetAllSection}
  </p>
  <div class="mt-5 flex items-center justify-end gap-2">
    <button
      type="button"
      use:pressable
      disabled={resettingAll}
      onclick={() => {
        showResetAllModal = false;
      }}
      class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {t.cancel}
    </button>
    <button
      type="button"
      use:pressable
      disabled={resettingAll}
      onclick={() => void handleConfirmResetAll()}
      class="btn-destructive-text press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {#if resettingAll}
        <LatticeLoader size="xs" tone="inherit" />
      {:else}
        <span>{t.resetAllBtn}</span>
      {/if}
    </button>
  </div>
</GlassDialog>

<GlassDialog
  open={Boolean(pendingDeleteHidden)}
  onClose={() => {
    if (!deletingHidden) pendingDeleteHidden = null;
  }}
>
  <h2 class="text-[17px] font-bold" style="color: var(--text);">{t.deleteMangaConfirmTitle}</h2>
  <p class="mt-2 text-[13px] leading-relaxed" style="color: var(--text-muted);">
    {pendingDeleteHidden?.title ?? ""}
  </p>
  <div class="mt-5 flex items-center justify-end gap-2">
    <button
      type="button"
      use:pressable
      disabled={deletingHidden}
      onclick={() => {
        pendingDeleteHidden = null;
      }}
      class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {t.cancel}
    </button>
    <button
      type="button"
      use:pressable
      disabled={deletingHidden}
      onclick={() => void handleConfirmDeleteHidden()}
      class="btn-destructive-text press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {#if deletingHidden}
        <LatticeLoader size="xs" tone="inherit" />
      {:else}
        <span>{t.deleteMangaBtn}</span>
      {/if}
    </button>
  </div>
</GlassDialog>
