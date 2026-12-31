<script lang="ts">
  import {
    ArrowLeft,
    BookOpen,
    HardDrive,
    Info,
    Shield,
    SlidersHorizontal,
    Wrench,
  } from "lucide-svelte";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { api, formatAppError } from "../lib/api";
  import GlassDialog from "../lib/components/GlassDialog.svelte";
  import HandPhoneIcon from "../lib/components/HandPhoneIcon.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import SettingsAboutView from "../lib/components/settings/SettingsAboutView.svelte";
  import SettingsAccessibilityView from "../lib/components/settings/SettingsAccessibilityView.svelte";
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
  import {
    animatePageSlide,
    PAGE_FLIP_DURATION_MS,
    pressable,
    readElementTranslateX,
  } from "../lib/motion";
  import { bodyPortal } from "../lib/portal";
  import { appReleaseStore } from "../lib/stores/appRelease.svelte";
  import { coverCache } from "../lib/stores/coverCache.svelte";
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
    HiddenMangaView,
    NotificationPermissionInfo,
    SettingsSection,
    StorageMangaItemView,
    StorageOverviewView,
    StorageSourceItemView,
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
    "accessibility",
    "network",
    "storage",
    "system",
    "about",
  ];

  const t = $derived(settingsStore.t);
  const s = $derived(settingsStore.value);

  const isSettingsRoute = $derived(router.current.name === "settings");
  let activeTab = $state<SettingsTabKey | null>(null);
  let subScreenTab = $state<SettingsTabKey | null>(null);
  let subScreenEnteringDir = $state<"forward" | "back" | null>(null);
  let subScreenEl = $state<HTMLDivElement | null>(null);
  let subScreenAnim: Animation | null = null;
  let subScreenToken = 0;
  let lastSettingsVisitSeq = -1;
  let wasOnSettingsRoute = false;
  let storageSubTab = $state<StorageSubTab>("manga");
  let navOrderOpen = $state(false);
  let readerBehaviorOpen = $state(false);
  let supplementalOpen = $state(false);
  let feedbackOpen = $state(false);
  let diagnosticsOpen = $state(false);

  let storageOverview = $state<StorageOverviewView | null>(null);
  let storageManga = $state<StorageMangaItemView[]>([]);
  let storageSources = $state<StorageSourceItemView[]>([]);
  let hiddenManga = $state<HiddenMangaView[]>([]);
  let clearingAllScope = $state<StorageSubTab | null>(null);
  let clearingScopeKey = $state<string | null>(null);
  let resettingSection = $state<SettingsSection | null>(null);
  let pendingResetSection = $state<SettingsSection | null>(null);
  let pendingResetSectionSnapshot = $state<SettingsSection | null>(null);
  let showResetAllModal = $state(false);
  let resettingAll = $state(false);
  let pendingDeleteHidden = $state<HiddenMangaView | null>(null);
  let deleteHiddenSnapshot = $state<HiddenMangaView | null>(null);
  let deletingHidden = $state(false);
  let notifPerm = $state<NotificationPermissionInfo>({ granted: true, canRequest: false });

  $effect(() => {
    if (pendingDeleteHidden) {
      deleteHiddenSnapshot = pendingDeleteHidden;
    }
  });

  $effect(() => {
    if (pendingResetSection) {
      pendingResetSectionSnapshot = pendingResetSection;
    }
  });

  function sectionDisplayTitle(section: SettingsSection | null): string {
    switch (section) {
      case "appearance":
        return t.appearanceSection;
      case "device":
        return t.deviceIdentitySection;
      case "reader":
        return t.readerSection;
      case "accessibility":
        return t.settingsTabAccessibility;
      case "updates":
        return t.updatesSection;
      case "sources":
        return t.sourcesSection;
      case "network":
        return t.netProtectionSection;
      case "cache":
        return t.cacheSection;
      default:
        return "";
    }
  }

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

  function clearSubScreenAnimStyles(el: HTMLElement | null) {
    if (!el) return;
    el.style.transform = "";
    el.style.willChange = "";
    el.style.pointerEvents = "";
    el.classList.remove("route-pane-edge-shadow", "route-pane-enter-right", "route-pane-enter-left");
  }

  function cancelSubScreenAnim() {
    subScreenToken += 1;
    if (subScreenAnim) {
      try {
        subScreenAnim.cancel();
      } catch {
      }
      subScreenAnim = null;
    }
    clearSubScreenAnimStyles(subScreenEl);
  }

  function runSubScreenSlide(
    mode: "enter" | "exit",
    dir: "forward" | "back",
    onDone?: () => void
  ) {
    const el = subScreenEl;
    if (!el) {
      subScreenEnteringDir = null;
      onDone?.();
      return;
    }
    const startX = subScreenAnim ? readElementTranslateX(el) : null;
    cancelSubScreenAnim();
    const token = subScreenToken;

    const from =
      startX !== null && Math.abs(startX) > 0.5
        ? `translate3d(${startX.toFixed(1)}px, 0, 0)`
        : mode === "enter"
          ? dir === "forward"
            ? "translate3d(100%, 0, 0)"
            : "translate3d(-100%, 0, 0)"
          : "translate3d(0%, 0, 0)";
    const to =
      mode === "enter"
        ? "translate3d(0%, 0, 0)"
        : dir === "forward"
          ? "translate3d(-100%, 0, 0)"
          : "translate3d(100%, 0, 0)";

    el.classList.remove("route-pane-enter-right", "route-pane-enter-left");
    el.style.willChange = "transform";
    el.style.pointerEvents = mode === "exit" ? "none" : "auto";
    if ((mode === "enter" && dir === "forward") || (mode === "exit" && dir === "back")) {
      el.classList.add("route-pane-edge-shadow");
    }

    const anim = animatePageSlide(el, from, to, PAGE_FLIP_DURATION_MS);
    if (!anim) {
      clearSubScreenAnimStyles(el);
      subScreenEnteringDir = null;
      onDone?.();
      return;
    }

    subScreenAnim = anim;
    void anim.finished.then(
      () => {
        if (token !== subScreenToken) return;
        subScreenEnteringDir = null;
        onDone?.();
        void tick().then(() => {
          if (token !== subScreenToken) return;
          try {
            anim.cancel();
          } catch {
          }
          if (subScreenAnim === anim) subScreenAnim = null;
          clearSubScreenAnimStyles(el);
        });
      },
      () => {}
    );
  }

  $effect(() => {
    const onSettings = isSettingsRoute;
    const seq = router.transitionSeq;
    const sec = focusSection;
    const sub = subTarget;
    const dir = router.transitionDir;

    untrack(() => {
      if (onSettings) {
        const isNewVisit = !wasOnSettingsRoute || seq !== lastSettingsVisitSeq;
        wasOnSettingsRoute = true;
        if (isNewVisit) {
          lastSettingsVisitSeq = seq;
          void refreshStorageData();
          void refreshNotifPermission();
          const mapped = mapSectionToTab(sec, sub);
          if (mapped) {
            activeTab = mapped;
            subScreenTab = mapped;
            router.settingsSubScreenActive = true;
            if (sub === "supplemental") supplementalOpen = true;
            if (sub === "feedback") feedbackOpen = true;
            const enterDir: "forward" | "back" = dir === "back" ? "back" : "forward";
            subScreenEnteringDir = dir === "none" ? null : enterDir;
            void tick().then(() => {
              if (dir !== "none") {
                runSubScreenSlide("enter", enterDir);
              }
              if (sub === "hidden") {
                document.getElementById("settings-hidden-manga")?.scrollIntoView({ behavior: "smooth" });
              }
            });
          } else {
            cancelSubScreenAnim();
            activeTab = null;
            subScreenTab = null;
            subScreenEnteringDir = null;
            router.settingsSubScreenActive = false;
          }
        }
      } else if (wasOnSettingsRoute) {
        wasOnSettingsRoute = false;
        if (subScreenTab !== null) {
          const exitDir: "forward" | "back" = dir === "back" ? "back" : "forward";
          activeTab = null;
          if (dir !== "none" && subScreenEl) {
            runSubScreenSlide("exit", exitDir, () => {
              subScreenTab = null;
            });
          } else {
            cancelSubScreenAnim();
            subScreenTab = null;
          }
        }
      }
    });
  });

  $effect(() => {
    if (!isSettingsRoute || (activeTab === null && subScreenTab === null)) return;
    return router.registerBackInterceptor(() => {
      if (router.current.name === "settings" && (activeTab !== null || subScreenTab !== null)) {
        closeCategory();
        return true;
      }
      return false;
    });
  });

  onDestroy(() => {
    cancelSubScreenAnim();
    router.settingsSubScreenActive = false;
  });

  const categories = $derived<SettingsCategoryMeta[]>([
    { id: "general", label: t.settingsTabGeneral },
    { id: "reader", label: t.settingsTabReader },
    { id: "accessibility", label: t.settingsTabAccessibility },
    { id: "network", label: t.settingsTabNetwork },
    { id: "storage", label: t.settingsTabStorage },
    { id: "system", label: t.settingsTabSystem },
    { id: "about", label: t.settingsTabAbout },
  ]);

  const activeCategoryLabel = $derived(
    categories.find((c) => c.id === (subScreenTab ?? activeTab))?.label ?? ""
  );

  async function refreshStorageData() {
    const [overview, mangaList, sourceList, hidden] = await Promise.all([
      api.storageOverview().catch(() => null),
      api.listStorageManga().catch(() => []),
      api.listStorageSources().catch(() => []),
      api.listHiddenManga().catch(() => []),
    ]);
    if (overview) storageOverview = overview;
    storageManga = mangaList;
    storageSources = sourceList;
    hiddenManga = hidden;
  }

  let notifPermCheckInFlight = false;
  let lastNotifPermCheckMs = 0;

  async function refreshNotifPermission(force = false) {
    const now = performance.now();
    if (notifPermCheckInFlight || (!force && now - lastNotifPermCheckMs < 350)) {
      return;
    }
    notifPermCheckInFlight = true;
    lastNotifPermCheckMs = now;
    try {
      notifPerm = await api.checkNotificationPermission();
    } catch {
    } finally {
      notifPermCheckInFlight = false;
    }
  }

  onMount(() => {
    void refreshStorageData();
    void refreshNotifPermission(true);
    const handlePermRefresh = () => {
      if (typeof document !== "undefined" && document.hidden) return;
      void refreshNotifPermission();
    };
    window.addEventListener("rtmaga:permissions-changed", handlePermRefresh);
    window.addEventListener("focus", handlePermRefresh);
    document.addEventListener("visibilitychange", handlePermRefresh);
    return () => {
      window.removeEventListener("rtmaga:permissions-changed", handlePermRefresh);
      window.removeEventListener("focus", handlePermRefresh);
      document.removeEventListener("visibilitychange", handlePermRefresh);
    };
  });

  const patch: SettingsPatchFn = (mutator, debounceMs = 0) => {
    settingsStore.update(mutator, debounceMs);
  };

  function requestResetSection(section: SettingsSection) {
    if (resettingSection) return;
    pendingResetSection = section;
  }

  async function confirmResetSection() {
    const section = pendingResetSection;
    if (!section || resettingSection) return;
    resettingSection = section;
    try {
      await settingsStore.resetSection(section);
      pendingResetSection = null;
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
      window.setTimeout(() => {
        void refreshNotifPermission(true);
      }, 650);
    } catch {
    }
  }

  async function handleClearAllLibraryManga() {
    if (clearingAllScope) return;
    clearingAllScope = "manga";
    try {
      const nextOverview = await api.clearAllLibraryManga();
      storageOverview = nextOverview;
      libraryCache.invalidate();
      coverCache.clear();
      void notificationsStore.refresh();
      updatesStore.setNewCountFromHistory(0);
      await refreshStorageData();
      toasts.push(t.storageAllMangaClearedToast, "success", 2000);
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      clearingAllScope = null;
    }
  }

  async function handleClearAllSavedSources() {
    if (clearingAllScope) return;
    clearingAllScope = "source";
    try {
      const nextOverview = await api.clearAllSavedSources();
      storageOverview = nextOverview;
      libraryCache.invalidateSources();
      await refreshStorageData();
      toasts.push(t.storageAllSourcesClearedToast, "success", 2000);
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      clearingAllScope = null;
    }
  }

  async function handleDeleteStorageManga(entry: StorageMangaItemView) {
    const key = `manga:${entry.mangaId}`;
    if (clearingScopeKey) return;
    clearingScopeKey = key;
    try {
      await api.deleteMangaPermanently(entry.mangaId);
      libraryCache.removeMangaEverywhere(entry.mangaId);
      coverCache.invalidate(entry.mangaId);
      void notificationsStore.refresh();
      updatesStore.setNewCountFromHistory(libraryCache.history.filter((it) => it.hasNew).length);
      await refreshStorageData();
      toasts.push(t.storageMangaClearedToast, "success", 1800);
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      clearingScopeKey = null;
    }
  }

  async function handleDeleteStorageSource(entry: StorageSourceItemView) {
    const key = `source:${entry.id}`;
    if (clearingScopeKey) return;
    clearingScopeKey = key;
    try {
      await api.deleteSavedSource(entry.id);
      libraryCache.invalidateSources();
      await refreshStorageData();
      toasts.push(t.storageSourceClearedToast, "success", 1800);
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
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
      coverCache.invalidate(target.id);
      void notificationsStore.refresh();
      updatesStore.setNewCountFromHistory(libraryCache.history.filter((it) => it.hasNew).length);
      pendingDeleteHidden = null;
      await refreshStorageData();
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      deletingHidden = false;
    }
  }

  async function openCategory(id: SettingsTabKey) {
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    const wasOpen = subScreenTab !== null && activeTab !== null;
    activeTab = id;
    subScreenTab = id;
    router.settingsSubScreenActive = true;
    if (id === "storage") {
      void refreshStorageData();
    }
    if (!wasOpen) {
      subScreenEnteringDir = "forward";
      await tick();
      if (subScreenEl) subScreenEl.scrollTop = 0;
      runSubScreenSlide("enter", "forward");
    } else {
      await tick();
      if (subScreenEl) subScreenEl.scrollTop = 0;
    }
  }

  function closeCategory() {
    if (activeTab === null && subScreenTab === null) return;
    activeTab = null;
    router.returnToSettingsRoot();
    if (subScreenEl) {
      runSubScreenSlide("exit", "back", () => {
        if (activeTab === null) {
          subScreenTab = null;
        }
      });
    } else {
      subScreenTab = null;
    }
  }
</script><div
  data-settings-surface="true"
  class="flex flex-col gap-4 pt-1"
  style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
>
  <h1 class="page-title">{t.navSettings}</h1>

  <nav aria-label={t.navSettings} class="card-surface overflow-hidden">
    {#each TAB_ORDER as tabId, idx (tabId)}
      {@const cat = categories.find((c) => c.id === tabId)!}
      {#if idx > 0}
        <div class="ml-[64px] mr-4 h-px" style="background-color: var(--divider);"></div>
      {/if}
      <button
        type="button"
        use:pressable
        onclick={() => void openCategory(cat.id)}
        class="press-spring press-row flex min-h-[60px] w-full items-center gap-3.5 px-4 py-3 text-left"
      >
        <span class="icon-tile">
          {#if cat.id === "general"}
            <SlidersHorizontal size={17} strokeWidth={1.9} />
          {:else if cat.id === "reader"}
            <BookOpen size={17} strokeWidth={1.9} />
          {:else if cat.id === "accessibility"}
            <HandPhoneIcon size={17} strokeWidth={1.9} />
          {:else if cat.id === "network"}
            <Shield size={17} strokeWidth={1.9} />
          {:else if cat.id === "storage"}
            <HardDrive size={17} strokeWidth={1.9} />
          {:else if cat.id === "system"}
            <Wrench size={17} strokeWidth={1.9} />
          {:else}
            <Info size={17} strokeWidth={1.9} />
          {/if}
        </span>
        <span class="min-w-0 flex-1 truncate text-[15px] font-semibold" style="color: var(--text);">
          {cat.label}
        </span>
      </button>
    {/each}
  </nav>

  <div class="canvas-meta-label px-1 text-[13px] font-medium" style="color: var(--text-muted);">
    v{appReleaseStore.currentVersion}
  </div>
</div>

{#if subScreenTab !== null}
  <div
    bind:this={subScreenEl}
    use:bodyPortal={{ zIndex: 25, lockScroll: false }}
    data-settings-surface="true"
    data-route-shell
    data-active-scroll-pane={isSettingsRoute && activeTab !== null ? "true" : undefined}
    data-settings-subscreen-scroll={isSettingsRoute && activeTab !== null ? "true" : undefined}
    class="route-subscreen-surface subscreen-scroll-area fixed inset-0 overflow-y-auto overflow-x-hidden overscroll-none touch-pan-y"
    class:route-pane-enter-right={subScreenEnteringDir === "forward"}
    class:route-pane-enter-left={subScreenEnteringDir === "back"}
  >
    <div class="flex min-h-full flex-col">
      <header
        class="settings-sub-header app-header-bar sticky top-0 z-30 flex shrink-0 items-center gap-3"
        style="padding-top: calc(10px + var(--safe-top)); padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right)); padding-bottom: 10px;"
      >
        <button
          type="button"
          use:pressable
          onclick={closeCategory}
          aria-label={t.back}
          class="glass-strong glass-topbar-pill press-spring flex h-10 w-10 shrink-0 items-center justify-center rounded-full"
          style="color: var(--text);"
        >
          <ArrowLeft size={19} strokeWidth={2.1} />
        </button>
        <h1 class="min-w-0 flex-1 truncate text-[19px] font-extrabold tracking-[-0.02em]" style="color: var(--text);">
          {activeCategoryLabel}
        </h1>
      </header>

      <div
        class="flex flex-col gap-5 pt-3 pb-4"
        style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
      >
        {#if subScreenTab === "general"}
          <SettingsGeneralView
            settings={s}
            {t}
            {notifPerm}
            {resettingSection}
            bind:navOrderOpen
            onPatch={patch}
            onResetSection={requestResetSection}
            onRequestNotifPermission={handleRequestNotifPermission}
          />
        {:else if subScreenTab === "reader"}
          <SettingsReaderView
            settings={s}
            {t}
            {resettingSection}
            bind:behaviorOpen={readerBehaviorOpen}
            onPatch={patch}
            onResetSection={requestResetSection}
            onOpenAccessibility={() => void openCategory("accessibility")}
          />
        {:else if subScreenTab === "accessibility"}
          <SettingsAccessibilityView
            settings={s}
            {t}
            {resettingSection}
            onPatch={patch}
            onResetSection={requestResetSection}
          />
        {:else if subScreenTab === "network"}
          <SettingsNetworkView
            settings={s}
            {t}
            {resettingSection}
            bind:supplementalOpen
            onPatch={patch}
            onResetSection={requestResetSection}
          />
        {:else if subScreenTab === "storage"}
          <SettingsStorageView
            {t}
            overview={storageOverview}
            {storageManga}
            {storageSources}
            {hiddenManga}
            bind:storageSubTab
            {clearingAllScope}
            {clearingScopeKey}
            onBackupImported={() => void refreshStorageData()}
            onClearAllManga={handleClearAllLibraryManga}
            onClearAllSources={handleClearAllSavedSources}
            onDeleteManga={handleDeleteStorageManga}
            onDeleteSource={handleDeleteStorageSource}
            onOpenHiddenManga={handleOpenHiddenManga}
            onUnhideManga={handleUnhideManga}
            onRequestDeleteHidden={(item) => {
              pendingDeleteHidden = item;
            }}
          />
        {:else if subScreenTab === "system"}
          <SettingsSystemView
            {t}
            bind:feedbackOpen
            bind:diagnosticsOpen
            onRequestResetAll={() => {
              showResetAllModal = true;
            }}
          />
        {:else if subScreenTab === "about"}
          <SettingsAboutView {t} />
        {/if}
      </div>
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
    {t.resetAllConfirmDesc}
  </p>
  <div class="one-handed-dialog-actions mt-5 flex items-center justify-end gap-2">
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
  open={Boolean(pendingResetSection)}
  onClose={() => {
    if (!resettingSection) pendingResetSection = null;
  }}
>
  <h2 class="text-[17px] font-bold" style="color: var(--text);">{t.resetSectionBtn}</h2>
  <p class="mt-2 text-[13px] leading-relaxed" style="color: var(--text-muted);">
    {t.resetSectionConfirmDesc(sectionDisplayTitle(pendingResetSectionSnapshot))}
  </p>
  <div class="one-handed-dialog-actions mt-5 flex items-center justify-end gap-2">
    <button
      type="button"
      use:pressable
      disabled={resettingSection !== null}
      onclick={() => {
        pendingResetSection = null;
      }}
      class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {t.cancel}
    </button>
    <button
      type="button"
      use:pressable
      disabled={resettingSection !== null}
      onclick={() => void confirmResetSection()}
      class="btn-destructive-text press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {#if resettingSection !== null}
        <LatticeLoader size="xs" tone="inherit" />
      {:else}
        <span>{t.resetSectionBtn}</span>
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
    {deleteHiddenSnapshot?.title ?? ""}
  </p>
  <div class="one-handed-dialog-actions mt-5 flex items-center justify-end gap-2">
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
