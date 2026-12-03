<script lang="ts">
  import {
    AlertTriangle,
    ChevronLeft,
    ChevronRight,
    Loader2,
    RotateCcw,
    Search,
    Sparkles,
    Trash2,
    X,
  } from "lucide-svelte";
  import { onMount, tick } from "svelte";
  import { api, formatAppError } from "../lib/api";
  import SettingsAccessibilityView from "../lib/components/settings/SettingsAccessibilityView.svelte";
  import SettingsCategoryNav from "../lib/components/settings/SettingsCategoryNav.svelte";
  import SettingsFloatingView from "../lib/components/settings/SettingsFloatingView.svelte";
  import SettingsGeneralView from "../lib/components/settings/SettingsGeneralView.svelte";
  import SettingsNetworkView from "../lib/components/settings/SettingsNetworkView.svelte";
  import SettingsReaderView from "../lib/components/settings/SettingsReaderView.svelte";
  import SettingsStorageView from "../lib/components/settings/SettingsStorageView.svelte";
  import SettingsSystemView from "../lib/components/settings/SettingsSystemView.svelte";
  import type {
    SettingsCategoryMeta,
    SettingsExpandKey,
    SettingsSearchEntry,
    SettingsTabKey,
    StorageSubTab,
  } from "../lib/components/settings/types";
  import { LANGUAGE_OPTIONS } from "../lib/i18n";
  import {
    adaptiveOverlay,
    backdropFade,
    badgePop,
    popoverPop,
    tabSlide,
    viewReveal,
  } from "../lib/motion";
  import { aiTranslateStore } from "../lib/stores/aiTranslate.svelte";
  import { appReleaseStore } from "../lib/stores/appRelease.svelte";
  import { deviceEnv } from "../lib/stores/deviceEnv.svelte";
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
  import { normalizeNavOrder } from "../lib/themeAccent";
  import type {
    CacheInfo,
    CacheMangaStats,
    CacheSourceStats,
    DoubleTapAction,
    HiddenMangaView,
    NavDestination,
    NotificationPermissionInfo,
    ReaderBg,
    Settings,
    SettingsSection,
  } from "../lib/types";

  let {
    focusSection,
    subTarget,
  }: {
    focusSection?: SettingsRouteSection;
    subTarget?: SettingsSubTarget;
  } = $props();

  const SETTINGS_TAB_ORDER: SettingsTabKey[] = [
    "general",
    "reader",
    "floating",
    "accessibility",
    "network",
    "storage",
    "system",
  ];

  let activeTab = $state<SettingsTabKey>("general");
  let settingsTabDir = $state<-1 | 0 | 1>(0);
  let mobileScreen = $state<"hub" | SettingsTabKey>("hub");
  let storageSubTab = $state<StorageSubTab>("source");
  let searchQuery = $state("");

  // Progressive-disclosure accordion states (auto-expanded by deep-links or search hits)
  let accentOpen = $state(false);
  let navOrderOpen = $state(false);
  let readerBehaviorOpen = $state(false);
  let floatingPlacementOpen = $state(false);
  let supplementalOpen = $state(false);
  let feedbackOpen = $state(false);
  let diagnosticsOpen = $state(false);

  // Storage & cache state
  let cache = $state<CacheInfo | null>(null);
  let cacheBySource = $state<CacheSourceStats[]>([]);
  let cacheByManga = $state<CacheMangaStats[]>([]);
  let hiddenManga = $state<HiddenMangaView[]>([]);
  let clearingCache = $state(false);
  let clearingScopeKey = $state<string | null>(null);

  // Reset & modal state
  let showResetAllModal = $state(false);
  let resettingSection = $state<SettingsSection | null>(null);
  let resettingAll = $state(false);
  let pendingDeleteHidden = $state<HiddenMangaView | null>(null);
  let deletingHidden = $state(false);
  let notifPerm = $state<NotificationPermissionInfo>({ granted: true, canRequest: false });

  const s = $derived(settingsStore.value);
  const t = $derived(settingsStore.t);
  const isHorizontal = $derived(s.reader.orientation === "horizontal");
  const navOrder = $derived(normalizeNavOrder(s.ui.navOrder));
  const normalizedQuery = $derived(searchQuery.trim().toLowerCase());
  const isSearching = $derived(normalizedQuery.length > 0);
  const settingsOneHanded = $derived(
    deviceEnv.isMobile ? s.accessibility.oneHandedMode : "default"
  );

  function navDestLabel(dest: NavDestination): string {
    switch (dest) {
      case "home":
        return t.navHome;
      case "sources":
        return t.navSources;
      case "bookmarks":
        return t.navBookmarks;
      case "history":
        return t.navHistory;
      case "settings":
        return t.navSettings;
    }
  }

  function readerBgLabel(bg: ReaderBg): string {
    if (bg === "dark") return t.bgDark;
    if (bg === "light") return t.bgLight;
    return t.bgAppTheme;
  }

  function doubleTapLabel(action: DoubleTapAction): string {
    if (action === "zoom") return t.doubleTapZoom;
    if (action === "toggle_toolbar") return t.doubleTapToggleToolbar;
    if (action === "next_page") return t.doubleTapNextPage;
    return t.doubleTapDisabled;
  }

  function speedValueLabel(kbps: number): string {
    if (kbps <= 0) return t.speedLimitUnlimited;
    if (kbps >= 1024 && kbps % 1024 === 0) return `${kbps / 1024} MB/s`;
    return `${kbps} KB/s`;
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function tabLabel(tab: SettingsTabKey): string {
    switch (tab) {
      case "general":
        return t.settingsTabGeneral;
      case "reader":
        return t.settingsTabReader;
      case "floating":
        return t.settingsTabFloating;
      case "accessibility":
        return t.settingsTabAccessibility;
      case "network":
        return t.settingsTabNetwork;
      case "storage":
        return t.settingsTabStorage;
      case "system":
        return t.settingsTabSystem;
    }
  }

  // Concise live summaries for category list & desktop header
  const activeLanguageLabel = $derived(
    LANGUAGE_OPTIONS.find((opt) => opt.code === s.language)?.label ?? s.language.toUpperCase()
  );

  const activeThemeLabel = $derived(
    s.theme === "dark" ? t.themeDark : s.theme === "light" ? t.themeLight : t.themeSystem
  );

  const generalSummaryText = $derived(`${activeThemeLabel} · ${activeLanguageLabel}`);

  const readerSummaryText = $derived.by(() => {
    if (isHorizontal) {
      const dir = s.reader.horizontal.direction === "rtl" ? t.dirRtlShort : t.dirLtrShort;
      const base = `${t.modeHorizontal} · ${dir} · ${s.reader.horizontal.pagesPerGroup}x`;
      return s.reader.horizontal.noGapMode ? `${base} · ${t.horizontalNoGapLabel}` : base;
    }
    const gapText = s.reader.vertical.noGapMode
      ? t.noGapModeLabel
      : `${s.reader.vertical.pageGapPx}px`;
    return `${t.modeVertical} · ${gapText}`;
  });

  const enabledFloatingCount = $derived(
    (s.floating.scrollToTopScreens.length > 0 ? 1 : 0) +
      (s.floating.showReaderSettings ? 1 : 0) +
      (s.floating.showOrientationLock ? 1 : 0)
  );

  const floatingSummaryText = $derived(
    `${t.settingsActiveButtonsCount(enabledFloatingCount)}${
      s.floating.autoDimInReader ? ` · ${t.floatingAutoDimLabel}` : ""
    }`
  );

  const oneHandedLabel = $derived(
    s.accessibility.oneHandedMode === "left"
      ? t.a11yOneHandedLeft
      : s.accessibility.oneHandedMode === "right"
        ? t.a11yOneHandedRight
        : t.a11yOneHandedDefault
  );

  const activeAiEngineLabel = $derived.by(() => {
    const engine = s.accessibility.translationEngine ?? aiTranslateStore.activeEngine;
    if (engine === "ai_local") {
      return aiTranslateStore.tier2Ready ? t.aiPillLocalBadge : t.aiPillGgFallbackBadge;
    }
    return t.aiPillGgBadge;
  });

  const accessibilitySummaryText = $derived.by(() => {
    const parts: string[] = [];
    if (deviceEnv.isMobile) parts.push(oneHandedLabel);
    parts.push(activeAiEngineLabel);
    if (s.accessibility.aiTranslationOverlay) {
      parts.push(t.a11yStatusReady);
    }
    return parts.join(" · ");
  });

  const networkSummaryText = $derived.by(() => {
    const dnsPart = s.doh.enabled ? `DNS ${s.doh.providerId}` : t.netSystemDns;
    return s.proxy.enabled ? `${dnsPart} · ${t.proxyEnabled}` : `${dnsPart} · LAN`;
  });

  const storageSummaryText = $derived.by(() => {
    const used = cache ? formatBytes(cache.bytes) : "…";
    const base = `${used} / ${s.cache.maxMb} MB`;
    return hiddenManga.length > 0
      ? `${base} · ${t.settingsHiddenTabLabel(hiddenManga.length)}`
      : base;
  });

  const systemSummaryText = $derived(
    `v${appReleaseStore.currentVersion} · ${t.diagnosticsSection}`
  );

  const categories = $derived<SettingsCategoryMeta[]>([
    { id: "general", label: t.settingsTabGeneral, summary: generalSummaryText },
    { id: "reader", label: t.settingsTabReader, summary: readerSummaryText },
    { id: "floating", label: t.settingsTabFloating, summary: floatingSummaryText },
    { id: "accessibility", label: t.settingsTabAccessibility, summary: accessibilitySummaryText },
    { id: "network", label: t.settingsTabNetwork, summary: networkSummaryText },
    { id: "storage", label: t.settingsTabStorage, summary: storageSummaryText },
    { id: "system", label: t.settingsTabSystem, summary: systemSummaryText },
  ]);

  const activeCategorySummary = $derived(
    categories.find((c) => c.id === activeTab)?.summary ?? ""
  );

  function sectionToTab(section: SettingsRouteSection | string): SettingsTabKey {
    switch (section) {
      case "appearance":
      case "device":
      case "updates":
      case "general":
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
      case "storage":
        return "storage";
      case "system":
      case "about":
        return "system";
      default:
        return "general";
    }
  }

  function expandAccordion(key: SettingsExpandKey) {
    switch (key) {
      case "accent":
        accentOpen = true;
        break;
      case "navOrder":
        navOrderOpen = true;
        break;
      case "readerBehavior":
        readerBehaviorOpen = true;
        break;
      case "floatingPlacement":
        floatingPlacementOpen = true;
        break;
      case "supplemental":
        supplementalOpen = true;
        break;
      case "feedback":
        feedbackOpen = true;
        break;
      case "diagnostics":
        diagnosticsOpen = true;
        break;
    }
  }

  function selectTab(tab: SettingsTabKey) {
    const prevIdx = SETTINGS_TAB_ORDER.indexOf(activeTab);
    const nextIdx = SETTINGS_TAB_ORDER.indexOf(tab);
    settingsTabDir = prevIdx === nextIdx ? 0 : nextIdx > prevIdx ? 1 : -1;
    activeTab = tab;
    mobileScreen = tab;
    searchQuery = "";
  }

  function backToMobileHub() {
    mobileScreen = "hub";
  }

  async function scrollToAnchor(anchorId: string) {
    await tick();
    const el = document.getElementById(anchorId);
    el?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  function openSearchHit(hit: SettingsSearchEntry) {
    activeTab = hit.tab;
    mobileScreen = hit.tab;
    searchQuery = "";
    if (hit.storageTab) {
      storageSubTab = hit.storageTab;
    }
    if (hit.expandKey) {
      expandAccordion(hit.expandKey);
    }
    if (hit.anchorId) {
      void scrollToAnchor(hit.anchorId);
    }
  }

  // Re-tapping Settings nav tab returns to Mobile Hub when no specific section is focused
  let lastNavPulse = router.navPulse;
  $effect(() => {
    const pulse = router.navPulse;
    if (pulse !== lastNavPulse) {
      lastNavPulse = pulse;
      if (!focusSection && !subTarget) {
        mobileScreen = "hub";
        searchQuery = "";
      }
    }
  });

  // Preserve ALL router.goSettings(section, subTarget) deep-links
  $effect(() => {
    const target = focusSection;
    const sub = subTarget;
    if (!target && !sub) return;
    let mapped: SettingsTabKey = target ? sectionToTab(target) : "general";
    let anchorId = target ? `settings-${target}` : "";
    if (sub === "supplemental") {
      mapped = "network";
      supplementalOpen = true;
      anchorId = "settings-supplemental-sources";
    } else if (sub === "feedback") {
      mapped = "system";
      feedbackOpen = true;
      anchorId = "settings-feedback";
    } else if (sub === "hidden") {
      mapped = "storage";
      storageSubTab = "hidden";
      anchorId = "settings-cache";
    }
    activeTab = mapped;
    mobileScreen = mapped;
    searchQuery = "";
    if (anchorId) {
      void scrollToAnchor(anchorId);
    }
  });

  // Instant search catalog preserving all EN + VI search keywords
  const searchCatalog = $derived.by<SettingsSearchEntry[]>(() => [
    {
      id: "appearance",
      tab: "general",
      anchorId: "settings-appearance",
      title: t.appearanceSection,
      subtitle: `${t.colorThemeLabel} · ${t.languageLabel}`,
      keywords: `${t.appearanceSection} ${t.languageLabel} ${t.languageDesc} ${t.colorThemeLabel} ${t.colorThemeDesc} appearance language theme light dark system giao dien ngon ngu chu de`,
    },
    {
      id: "accent",
      tab: "general",
      anchorId: "settings-accent",
      expandKey: "accent",
      title: t.accentColorTitle,
      subtitle: t.accentColorDesc,
      keywords: `${t.accentColorTitle} ${t.accentColorDesc} accent color palette hex mau chu dao`,
    },
    {
      id: "navigation",
      tab: "general",
      anchorId: "settings-navigation",
      expandKey: "navOrder",
      title: t.navOrderSection,
      subtitle: navOrder.map((d) => navDestLabel(d)).join(" · "),
      keywords: `${t.navOrderSection} ${t.navOrderDesc} ${t.navHome} ${t.navSources} ${t.navBookmarks} ${t.navHistory} ${t.navSettings} navigation sidebar bottom tab order position rearrange dieu huong vi tri thu tu`,
    },
    {
      id: "device",
      tab: "general",
      anchorId: "settings-device",
      title: t.deviceIdentitySection,
      subtitle: s.device.customName || deviceEnv.info.realDeviceName,
      keywords: `${t.deviceIdentitySection} ${t.deviceDetectedLabel} ${t.deviceCustomNameLabel} ${t.deviceCustomNameDesc} device identity name lan sync thiet bi ten`,
    },
    {
      id: "updates",
      tab: "general",
      anchorId: "settings-updates",
      title: t.updatesSection,
      subtitle: `${t.everyHours(s.updates.intervalHours)} · ${t.notificationsLabel}`,
      keywords: `${t.updatesSection} ${t.autoCheckLabel} ${t.autoCheckDesc} ${t.checkIntervalLabel} ${t.notificationsLabel} ${t.notificationsDesc} updates chapter check interval notifications cap nhat chuong thong bao`,
    },
    {
      id: "app-updates",
      tab: "general",
      anchorId: "settings-app-updates",
      title: t.appUpdatesSection,
      subtitle: t.appVersionLabel(appReleaseStore.currentVersion),
      keywords: `${t.appUpdatesSection} ${t.checkAppUpdatesLabel} ${t.checkAppUpdatesDesc} app update release version phien ban`,
    },
    {
      id: "reader-layout",
      tab: "reader",
      anchorId: "settings-reader",
      title: `${t.readerSection} · ${t.readerCatLayout}`,
      subtitle: readerSummaryText,
      keywords: `${t.readerSection} ${t.readerCatLayout} ${t.readingModeLabel} ${t.readingModeDesc} ${t.noGapModeLabel} ${t.noGapModeDesc} ${t.gapDesc} ${t.verticalMarginDesc} ${t.horizontalDirLabel} ${t.pagesPerGroupLabel} ${t.horizontalNoGapLabel} ${t.centerGroupsLabel} ${t.autoAppendNext} reader trinh doc layout mode vertical horizontal gap no-gap seamless joined dinh lien margin group cuon doc ngang khoang cach le`,
    },
    {
      id: "reader-display",
      tab: "reader",
      anchorId: "settings-reader-display",
      title: `${t.readerSection} · ${t.readerCatDisplay}`,
      subtitle: `${readerBgLabel(s.reader.readerBg)}${s.reader.autoWebtoonDetect ? " · Webtoon" : ""}`,
      keywords: `${t.readerCatDisplay} ${t.readerBg} ${t.readerBgDesc} ${t.dimUnfocusedLabel} ${t.dimUnfocusedDesc} ${t.autoWebtoonLabel} ${t.autoWebtoonDesc} display background theme dark light dim unfocused webtoon hien thi nen lam toi`,
    },
    {
      id: "reader-controls",
      tab: "reader",
      anchorId: "settings-reader-controls",
      title: `${t.readerSection} · ${t.readerCatControls}`,
      subtitle: doubleTapLabel(s.reader.behavior.doubleTapAction),
      keywords: `${t.readerCatControls} ${t.doubleTapActionLabel} ${t.doubleTapActionDesc} ${t.tapZonesLabel} ${t.tapZonesDesc} ${t.toolbarAutoHideLabel} controls gestures double tap zoom toolbar auto hide dieu khien cham dup thanh cong cu`,
    },
    {
      id: "reader-behavior",
      tab: "reader",
      anchorId: "settings-reader-behavior",
      expandKey: "readerBehavior",
      title: `${t.readerSection} · ${t.readerCatBehavior}`,
      subtitle: t.preloadLabel(s.reader.preloadImages),
      keywords: `${t.readerCatBehavior} ${t.keepScreenOnLabel} ${t.autoMarkReadLabel} ${t.skipBrokenImagesLabel} ${t.navigationSpeedDesc} ${t.preloadDesc} speed wheel scroll keyboard screen awake behavior performance mark read broken image skip preload toc do man hinh da doc anh hong`,
    },
    {
      id: "floating",
      tab: "floating",
      anchorId: "settings-floating",
      title: t.floatingSection,
      subtitle: floatingSummaryText,
      keywords: `${t.floatingSection} ${t.floatingSubtitle} ${t.floatingScrollTopScreens} ${t.floatingReaderSettingsLabel} ${t.floatingOrientationLockLabel} ${t.floatingAutoDimLabel} floating scroll top orientation lock button nut noi`,
    },
    {
      id: "floating-placement",
      tab: "floating",
      anchorId: "settings-floating-placement",
      expandKey: "floatingPlacement",
      title: `${t.floatingSection} · ${t.floatingPositionLabel}`,
      subtitle: `${t.floatingEdgeLeft} / ${t.floatingEdgeRight}`,
      keywords: `${t.floatingPositionLabel} ${t.floatingScrollTopPos} ${t.floatingEdgeLeft} ${t.floatingEdgeRight} position edge placement vi tri nut noi`,
    },
    {
      id: "accessibility",
      tab: "accessibility",
      anchorId: "settings-accessibility",
      title: t.settingsTabAccessibility,
      subtitle: accessibilitySummaryText,
      keywords: `${t.settingsTabAccessibility} ${t.a11yOneHandedTitle} ${t.a11yTranslationEngineTitle} ${t.a11yGgTranslateToggleTitle} ${t.a11yLocalAiTranslateToggleTitle} ${t.aiEngineGgLabel} ${t.aiEngineLocalLabel} ${t.a11yBubbleZoomTitle} ${t.a11yAiTranslateTitle} ${t.aiNewCharPromptToggle} ${t.a11yTargetLangTitle} ${t.a11yModelSectionTitle} ${t.a11yOcrEngineTitle} ${t.a11yModelTier2Title} accessibility one handed left right gg translate gg dich ai local bubble zoom ocr qwen tro nang mot tay phong to khung thoai dich dong co dich ngon ngu`,
    },
    {
      id: "network",
      tab: "network",
      anchorId: "settings-network",
      title: t.netProtectionSection,
      subtitle: networkSummaryText,
      keywords: `${t.netProtectionSection} ${t.netProtectionSubtitle} ${t.proxySection} ${t.proxySubtitle} dns doh cloudflare quad9 adguard nextdns proxy socks5 http domain rules mang bao ve`,
    },
    {
      id: "sources",
      tab: "network",
      anchorId: "settings-sources",
      title: t.sourcesSection,
      subtitle: `${speedValueLabel(s.sources.speedLimitKbps)} · ${t.headlessLabel}`,
      keywords: `${t.sourcesSection} ${t.headlessLabel} ${t.headlessDesc} ${t.speedLimitLabel} ${t.speedLimitDesc} sources headless browser speed limit bandwidth throttle toc do tai bang thong`,
    },
    {
      id: "lan-sync",
      tab: "network",
      anchorId: "settings-network",
      title: t.syncSection,
      subtitle: t.syncSubtitle,
      keywords: `${t.syncSection} ${t.syncSubtitle} lan sync qr pin transfer wifi dong bo`,
    },
    {
      id: "supplemental-sources",
      tab: "network",
      anchorId: "settings-supplemental-sources",
      expandKey: "supplemental",
      title: t.suppSourcesTitle,
      subtitle: t.suppSourcesDesc,
      keywords: `${t.suppSourcesTitle} ${t.suppSourcesDesc} ${t.navSources} supplemental nguon bo sung`,
    },
    {
      id: "rtmaga-backup",
      tab: "storage",
      title: t.rtmagaBackupTitle,
      subtitle: ".rtmaga · LZ4 · CRC32",
      keywords: `${t.rtmagaBackupTitle} ${t.rtmagaBackupDesc} rtmaga backup export import restore smart merge overwrite sao luu khoi phuc`,
    },
    {
      id: "cache",
      tab: "storage",
      anchorId: "settings-cache",
      title: t.cacheSection,
      subtitle: storageSummaryText,
      keywords: `${t.cacheSection} ${t.cacheUsageLabel} ${t.cacheBySourceTitle} ${t.cacheByMangaTitle} cache disk storage clear source manga bo nho dem xoa`,
    },
    {
      id: "hidden",
      tab: "storage",
      anchorId: "settings-cache",
      storageTab: "hidden",
      title: t.hiddenMangaSection,
      subtitle: `${hiddenManga.length}`,
      keywords: `${t.hiddenMangaSection} ${t.hiddenMangaDesc} hidden hide unhide restore manga truyen an`,
    },
    {
      id: "feedback",
      tab: "system",
      anchorId: "settings-feedback",
      expandKey: "feedback",
      title: t.feedbackSectionTitle,
      subtitle: t.feedbackSectionDesc,
      keywords: `${t.feedbackSectionTitle} ${t.feedbackSectionDesc} feedback bug report issue github bao loi gop y`,
    },
    {
      id: "diagnostics",
      tab: "system",
      anchorId: "settings-diagnostics",
      expandKey: "diagnostics",
      title: t.diagnosticsSection,
      subtitle: t.diagnosticsDesc,
      keywords: `${t.diagnosticsSection} ${t.diagnosticsDesc} diagnostics crash error logs export bug nhat ky loi`,
    },
    {
      id: "reset-all",
      tab: "system",
      anchorId: "settings-reset-all",
      title: t.resetAllSection,
      subtitle: t.resetAllDesc,
      keywords: `${t.resetAllSection} ${t.resetAllDesc} reset default settings khoi phuc mac dinh`,
    },
  ]);

  const searchHits = $derived.by(() => {
    if (!normalizedQuery) return [];
    const tokens = normalizedQuery.split(/\s+/).filter(Boolean);
    return searchCatalog.filter((entry) => {
      const hay = `${entry.title} ${entry.subtitle} ${entry.keywords}`.toLowerCase();
      return tokens.every((tok) => hay.includes(tok));
    });
  });

  async function loadCacheInfo() {
    try {
      const [info, sources, mangas] = await Promise.all([
        api.cacheInfo(),
        api.listCacheBySource(),
        api.listCacheByManga(),
      ]);
      cache = info;
      cacheBySource = sources;
      cacheByManga = mangas;
    } catch {
      cache = null;
      cacheBySource = [];
      cacheByManga = [];
    }
  }

  async function loadHiddenManga() {
    try {
      hiddenManga = await api.listHiddenManga();
    } catch {
      hiddenManga = [];
    }
  }

  onMount(() => {
    void aiTranslateStore.init();
    void (async () => {
      try {
        notifPerm = await api.checkNotificationPermission();
      } catch {
        notifPerm = { granted: true, canRequest: false };
      }
      await loadHiddenManga();
    })();

    const unregisterBack = router.registerBackInterceptor(() => {
      if (showResetAllModal) {
        if (!resettingAll) showResetAllModal = false;
        return true;
      }
      if (pendingDeleteHidden) {
        if (!deletingHidden) pendingDeleteHidden = null;
        return true;
      }
      if (searchQuery.trim()) {
        searchQuery = "";
        return true;
      }
      if (typeof window !== "undefined" && window.innerWidth < 768 && mobileScreen !== "hub") {
        mobileScreen = "hub";
        return true;
      }
      return false;
    });

    return () => {
      unregisterBack();
    };
  });

  $effect(() => {
    void s.cache.maxMb;
    const timer = window.setTimeout(() => {
      void loadCacheInfo();
    }, 300);
    return () => window.clearTimeout(timer);
  });

  function patch(mutator: (draft: Settings) => void, debounceMs = 0) {
    settingsStore.update(mutator, debounceMs);
  }

  async function requestAndroidNotifPermission() {
    try {
      notifPerm = await api.requestNotificationPermission();
    } catch {
      // Ignore outside Android.
    }
  }

  async function handleResetSection(section: SettingsSection) {
    if (resettingSection) return;
    resettingSection = section;
    try {
      await settingsStore.resetSection(section);
      if (section === "accessibility") {
        await aiTranslateStore.refreshStatus();
      }
    } finally {
      resettingSection = null;
    }
  }

  async function handleResetAll() {
    if (resettingAll) return;
    resettingAll = true;
    try {
      await settingsStore.resetAll();
      await aiTranslateStore.refreshStatus();
      showResetAllModal = false;
    } finally {
      resettingAll = false;
    }
  }

  async function clearAllCache() {
    clearingCache = true;
    try {
      cache = await api.clearImageCache();
      cacheBySource = [];
      cacheByManga = [];
      toasts.push(t.toastCacheCleared, "success");
    } catch {
      toasts.push(t.toastCacheClearFailed, "error");
    } finally {
      clearingCache = false;
    }
  }

  async function clearSourceCache(site: string) {
    const key = `site:${site}`;
    clearingScopeKey = key;
    try {
      cache = await api.clearCacheBySource(site);
      await loadCacheInfo();
      toasts.push(t.toastScopedCacheCleared(site), "success", 2200);
    } catch {
      toasts.push(t.toastCacheClearFailed, "error");
    } finally {
      clearingScopeKey = null;
    }
  }

  async function clearMangaCache(entry: CacheMangaStats) {
    const key = `manga:${entry.mangaId}`;
    clearingScopeKey = key;
    try {
      cache = await api.clearCacheByManga(entry.mangaId);
      await loadCacheInfo();
      toasts.push(t.toastScopedCacheCleared(entry.title), "success", 2200);
    } catch {
      toasts.push(t.toastCacheClearFailed, "error");
    } finally {
      clearingScopeKey = null;
    }
  }

  function openHiddenManga(item: HiddenMangaView, triggerEl?: HTMLElement | null) {
    libraryCache.setMangaPreview({
      id: item.id,
      title: item.title,
      coverToken: item.coverToken,
      site: item.site,
      hidden: true,
    });
    const coverEl = triggerEl?.querySelector<HTMLElement>("[data-hidden-cover]") ?? null;
    if (coverEl && item.coverToken) {
      heroTransitionStore.captureFromElement(coverEl, item.coverToken, item.id);
    }
    router.stampSettingsLocation("cache", "hidden");
    router.goManga(item.id);
  }

  async function unhideManga(item: HiddenMangaView) {
    try {
      await api.setMangaHidden(item.id, "unhide");
      hiddenManga = hiddenManga.filter((m) => m.id !== item.id);
      void notificationsStore.refresh();
      toasts.push(t.toastMangaUnhidden(item.title), "success", 2200);
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error");
    }
  }

  async function confirmDeleteHiddenManga() {
    if (!pendingDeleteHidden || deletingHidden) return;
    deletingHidden = true;
    try {
      const target = pendingDeleteHidden;
      await api.deleteMangaPermanently(target.id);
      hiddenManga = hiddenManga.filter((m) => m.id !== target.id);
      libraryCache.removeMangaEverywhere(target.id);
      updatesStore.setNewCountFromHistory(libraryCache.history.filter((h) => h.hasNew).length);
      pendingDeleteHidden = null;
      void notificationsStore.refresh();
      void loadCacheInfo();
      toasts.push(t.toastMangaDeleted, "info", 2400);
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error");
    } finally {
      deletingHidden = false;
    }
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    if (showResetAllModal && !resettingAll) {
      showResetAllModal = false;
    } else if (pendingDeleteHidden && !deletingHidden) {
      pendingDeleteHidden = null;
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<div class="settings-shell mx-auto flex w-full min-w-0 max-w-5xl flex-col gap-5 px-4 py-4 sm:px-6 sm:py-6">
  <!-- Header Bar -->
  <header class="flex flex-wrap items-center justify-between gap-3">
    <!-- Mobile Drill-Down Back Header (< 768px) -->
    {#if mobileScreen !== "hub" && !isSearching}
      <div
        in:popoverPop|local={{ duration: 150, y: 0 }}
        class="flex w-full items-center gap-2.5 md:hidden {settingsOneHanded === 'right'
          ? 'flex-row-reverse justify-between'
          : 'justify-start'}"
      >
        <button
          type="button"
          onclick={backToMobileHub}
          class="gpu-press inline-flex min-h-[40px] items-center gap-1 rounded-xl border px-3 py-1.5 text-sm font-semibold"
          style="border-color: var(--border); background-color: var(--surface); color: var(--text);"
          aria-label={t.back}
        >
          <ChevronLeft size={16} aria-hidden="true" />
          <span>{t.back}</span>
        </button>
        <h2 class="min-w-0 truncate text-base font-bold tracking-tight">
          {tabLabel(mobileScreen)}
        </h2>
      </div>
    {/if}

    <!-- Desktop Title & Mobile Hub Title -->
    <div
      class="{mobileScreen !== 'hub' && !isSearching ? 'hidden md:flex' : 'flex'} items-center gap-2.5"
    >
      <h1 class="text-xl font-bold tracking-tight sm:text-2xl">{t.settingsTitle}</h1>
    </div>

    <!-- Compact Instant Search (Visible on Desktop always & Mobile Hub/Searching) -->
    <div
      class="{mobileScreen !== 'hub' && !isSearching
        ? 'hidden md:flex'
        : 'flex'} w-full items-center gap-2 sm:w-auto sm:min-w-64 sm:max-w-sm sm:flex-1"
    >
      <div
        class="search-box flex min-h-[40px] flex-1 items-center gap-2 rounded-xl border px-3 py-1.5"
        style="background-color: var(--surface); border-color: var(--border);"
      >
        <Search size={14} aria-hidden="true" class="shrink-0" style="color: var(--text-muted);" />
        <input
          type="text"
          bind:value={searchQuery}
          placeholder={t.settingsSearchPlaceholder}
          class="w-full bg-transparent text-xs outline-none sm:text-sm"
        />
        {#if searchQuery}
          <span transition:badgePop|local class="inline-flex">
            <button
              type="button"
              onclick={() => {
                searchQuery = "";
              }}
              class="gpu-press rounded-md p-1 opacity-75 hover:opacity-100"
              style="color: var(--text-muted);"
              aria-label={t.settingsSearchClear}
            >
              <X size={14} aria-hidden="true" />
            </button>
          </span>
        {/if}
      </div>
    </div>
  </header>

  <!-- Global Instant Search Results -->
  {#if isSearching}
    {#if searchHits.length === 0}
      <div
        in:viewReveal|local={{ duration: 150, y: 4 }}
        class="flex flex-col items-center gap-3 rounded-2xl border border-dashed py-12 text-center"
        style="border-color: var(--border); color: var(--text-muted);"
      >
        <Search size={22} aria-hidden="true" />
        <div class="text-sm font-medium" style="color: var(--text);">
          {t.settingsSearchEmpty(searchQuery)}
        </div>
        <button
          type="button"
          onclick={() => {
            searchQuery = "";
          }}
          class="gpu-press min-h-[36px] rounded-xl border px-3.5 py-1.5 text-xs font-semibold"
          style="border-color: var(--border); background-color: var(--surface); color: var(--text);"
        >
          {t.settingsSearchClear}
        </button>
      </div>
    {:else}
      <div
        in:viewReveal|local={{ duration: 150, y: 4 }}
        class="overflow-hidden rounded-2xl border"
        style="border-color: var(--border); background-color: var(--surface); box-shadow: var(--shadow-sm);"
      >
        {#each searchHits as hit, idx (hit.id)}
          <button
            type="button"
            onclick={() => openSearchHit(hit)}
            class="search-hit-row flex min-h-[56px] w-full items-center justify-between gap-3 px-4 py-3 text-left"
            class:search-hit-divider={idx > 0}
          >
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span class="truncate text-sm font-semibold" style="color: var(--text);">
                  {hit.title}
                </span>
                <span
                  class="shrink-0 rounded-md px-1.5 py-0.5 text-[10px] font-semibold"
                  style="background-color: var(--accent-soft); color: var(--accent);"
                >
                  {tabLabel(hit.tab)}
                </span>
              </div>
              <div class="mt-0.5 truncate text-xs" style="color: var(--text-muted);">
                {hit.subtitle}
              </div>
            </div>
            <ChevronRight size={15} aria-hidden="true" class="shrink-0" style="color: var(--text-muted);" />
          </button>
        {/each}
      </div>
    {/if}
  {:else}
    <!-- Master-Detail Layout (Desktop: Sticky Left Sidebar + Right Pane | Mobile: Landing List -> Drill-Down) -->
    <div class="flex flex-col gap-5 md:flex-row md:items-start md:gap-7">
      <!-- Desktop Left Category Sidebar -->
      <aside class="hidden w-56 shrink-0 md:sticky md:top-5 md:flex md:flex-col lg:w-60">
        <SettingsCategoryNav
          {categories}
          {activeTab}
          variant="sidebar"
          ariaLabel={t.settingsTitle}
          onSelect={selectTab}
        >
          {#snippet footer()}
            <div class="flex items-center justify-between gap-2 px-2 text-xs" style="color: var(--text-muted);">
              <span class="truncate font-medium">RtMaga v{appReleaseStore.currentVersion}</span>
              <button
                type="button"
                onclick={() => {
                  showResetAllModal = true;
                }}
                class="sidebar-reset-btn"
                title={t.resetAllSection}
                aria-label={t.resetAllSection}
              >
                <RotateCcw size={13} aria-hidden="true" />
              </button>
            </div>
          {/snippet}
        </SettingsCategoryNav>
      </aside>

      <!-- Mobile Landing Category List (< 768px) -->
      {#if mobileScreen === "hub"}
        <div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-4 md:hidden">
          <SettingsCategoryNav
            {categories}
            {activeTab}
            variant="mobile-list"
            ariaLabel={t.settingsTitle}
            onSelect={selectTab}
          />

          <div
            class="flex items-center justify-between rounded-2xl border px-4 py-3 text-xs"
            style="border-color: var(--border); background-color: var(--surface); color: var(--text-muted);"
          >
            <span class="font-medium">RtMaga · v{appReleaseStore.currentVersion}</span>
            {#if appReleaseStore.release?.updateAvailable}
              <button
                type="button"
                onclick={() => appReleaseStore.openPrompt()}
                class="inline-flex items-center gap-1 font-semibold"
                style="color: var(--accent);"
              >
                <Sparkles size={13} aria-hidden="true" />
                <span>v{appReleaseStore.release.latestVersion}</span>
              </button>
            {:else}
              <span class="font-medium" style="color: #10b981;">{t.settingsUpToDateShort}</span>
            {/if}
          </div>
        </div>
      {/if}

      <!-- Standardized Detail Content Pane -->
      <div class="min-w-0 flex-1 max-w-3xl {mobileScreen === 'hub' ? 'hidden md:block' : 'block'}">
        {#key activeTab}
          <div
            in:tabSlide|local={{
              dir: settingsTabDir,
              axis: "y",
              duration: 175,
              distance: 18,
            }}
          >
            <!-- Desktop Category Heading -->
            <div
              class="mb-5 hidden items-baseline justify-between gap-4 border-b pb-3 md:flex"
              style="border-color: var(--border);"
            >
              <h2 class="text-lg font-semibold tracking-tight" style="color: var(--text);">
                {tabLabel(activeTab)}
              </h2>
              {#if activeCategorySummary}
                <span class="truncate text-xs" style="color: var(--text-muted);">
                  {activeCategorySummary}
                </span>
              {/if}
            </div>

            {#if activeTab === "general"}
              <SettingsGeneralView
                settings={s}
                {t}
                {notifPerm}
                {resettingSection}
                bind:accentOpen
                bind:navOrderOpen
                onPatch={patch}
                onResetSection={handleResetSection}
                onRequestNotifPermission={requestAndroidNotifPermission}
              />
            {:else if activeTab === "reader"}
              <SettingsReaderView
                settings={s}
                {t}
                {resettingSection}
                bind:behaviorOpen={readerBehaviorOpen}
                onPatch={patch}
                onResetSection={handleResetSection}
                onOpenAccessibility={() => selectTab("accessibility")}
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
                {activeLanguageLabel}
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
                onBackupImported={() => {
                  void loadHiddenManga();
                  void loadCacheInfo();
                }}
                onClearAllCache={clearAllCache}
                onClearSourceCache={clearSourceCache}
                onClearMangaCache={clearMangaCache}
                onOpenHiddenManga={openHiddenManga}
                onUnhideManga={unhideManga}
                onRequestDeleteHidden={(item) => {
                  pendingDeleteHidden = item;
                }}
              />
            {:else}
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
        {/key}
      </div>
    </div>
  {/if}
</div>

<!-- Reset All Settings Confirmation Modal -->
{#if showResetAllModal}
  <div
    class="fixed inset-0 z-50 flex items-end justify-center p-0 sm:items-center sm:p-4"
    style="padding-top: max(1rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    role="dialog"
    aria-modal="true"
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local
      onclick={() => {
        if (!resettingAll) showResetAllModal = false;
      }}
      class="modal-backdrop fixed inset-0"
    ></div>

    <div
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      class="modal-cq relative z-10 flex max-h-[calc(var(--app-height,100dvh)-1.5rem-var(--safe-top)-var(--ime-bottom))] w-full max-w-md flex-col gap-4 overflow-y-auto overscroll-contain rounded-t-3xl border-t p-5 sm:max-h-[calc(var(--app-height,100dvh)-2rem-var(--safe-top)-var(--safe-bottom)-var(--ime-bottom))] sm:rounded-2xl sm:border"
      style="background-color: var(--surface); border-color: var(--border); box-shadow: var(--shadow-lg); padding-bottom: max(1.25rem, var(--safe-bottom));"
    >
      <div class="sheet-handle -mt-2 sm:hidden" aria-hidden="true"></div>
      <div class="flex items-start gap-3">
        <div
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl"
          style="background-color: var(--accent-soft); color: var(--accent);"
        >
          <RotateCcw size={18} aria-hidden="true" />
        </div>
        <div>
          <h3 class="text-base font-bold">{t.resetAllConfirmTitle}</h3>
          <p class="mt-1 text-xs leading-relaxed" style="color: var(--text-muted);">
            {t.resetAllConfirmDesc}
          </p>
        </div>
      </div>
      <div class="modal-footer-stack flex items-center justify-end gap-2 pt-1">
        <button
          type="button"
          disabled={resettingAll}
          onclick={() => (showResetAllModal = false)}
          class="gpu-press min-h-[42px] rounded-xl border px-4 py-2 text-xs font-medium"
          style="border-color: var(--border); background-color: var(--surface-subtle);"
        >
          {t.cancel}
        </button>
        <button
          type="button"
          disabled={resettingAll}
          onclick={handleResetAll}
          class="gpu-press inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white disabled:opacity-50"
          style="background-color: var(--danger);"
        >
          {#if resettingAll}
            <Loader2 size={13} class="animate-spin" />
          {:else}
            <RotateCcw size={13} aria-hidden="true" />
          {/if}
          <span>{t.resetAllBtn}</span>
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- Hidden Manga Permanent Delete Modal -->
{#if pendingDeleteHidden}
  <div
    class="fixed inset-0 z-50 flex items-end justify-center p-0 sm:items-center sm:p-4"
    style="padding-top: max(1rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    role="dialog"
    aria-modal="true"
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local
      onclick={() => {
        if (!deletingHidden) pendingDeleteHidden = null;
      }}
      class="modal-backdrop fixed inset-0"
    ></div>

    <div
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      class="modal-cq relative z-10 flex max-h-[calc(var(--app-height,100dvh)-1.5rem-var(--safe-top)-var(--ime-bottom))] w-full max-w-md flex-col gap-4 overflow-y-auto overscroll-contain rounded-t-3xl border-t p-5 sm:max-h-[calc(var(--app-height,100dvh)-2rem-var(--safe-top)-var(--safe-bottom)-var(--ime-bottom))] sm:rounded-2xl sm:border"
      style="background-color: var(--surface); border-color: var(--border); box-shadow: var(--shadow-lg); padding-bottom: max(1.25rem, var(--safe-bottom));"
    >
      <div class="sheet-handle -mt-2 sm:hidden" aria-hidden="true"></div>
      <div class="flex items-start gap-3">
        <div
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl"
          style="background-color: rgba(239, 68, 68, 0.14); color: var(--danger);"
        >
          <AlertTriangle size={18} aria-hidden="true" />
        </div>
        <div>
          <h3 class="text-base font-bold">{t.deleteMangaConfirmTitle}</h3>
          <p class="mt-1 text-xs leading-relaxed" style="color: var(--text-muted);">
            {t.deleteMangaConfirmScope(pendingDeleteHidden.title)}
          </p>
        </div>
      </div>
      <div class="modal-footer-stack flex items-center justify-end gap-2 pt-1">
        <button
          type="button"
          disabled={deletingHidden}
          onclick={() => (pendingDeleteHidden = null)}
          class="gpu-press min-h-[42px] rounded-xl border px-4 py-2 text-xs font-medium"
          style="border-color: var(--border); background-color: var(--surface-subtle);"
        >
          {t.cancel}
        </button>
        <button
          type="button"
          disabled={deletingHidden}
          onclick={confirmDeleteHiddenManga}
          class="gpu-press inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white disabled:opacity-50"
          style="background-color: var(--danger);"
        >
          {#if deletingHidden}
            <Loader2 size={13} class="animate-spin" />
          {:else}
            <Trash2 size={13} aria-hidden="true" />
          {/if}
          <span>{t.deleteMangaConfirmBtn}</span>
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .search-box:focus-within {
    border-color: var(--accent);
  }

  .search-hit-row {
    background: transparent;
    border: none;
    cursor: pointer;
    transition: background-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1));
  }

  .search-hit-divider {
    border-top: 1px solid var(--border);
  }

  .search-hit-row:hover {
    background-color: var(--surface-hover);
  }

  .sidebar-reset-btn {
    display: inline-flex;
    width: 1.9rem;
    height: 1.9rem;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 0.55rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text-muted);
    cursor: pointer;
  }

  .sidebar-reset-btn:hover {
    color: var(--text);
    background-color: var(--surface-hover);
  }

  @media (max-height: 540px) {
    .settings-shell {
      padding-top: 0.55rem;
      padding-bottom: 1rem;
      gap: 0.75rem;
    }
  }
</style>
