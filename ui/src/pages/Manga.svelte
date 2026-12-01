<script lang="ts">
  import {
    AlertTriangle,
    ArrowDownUp,
    ArrowLeft,
    Bookmark,
    BookOpen,
    Check,
    CheckCircle2,
    ChevronDown,
    Copy,
    CornerDownLeft,
    ExternalLink,
    Eye,
    EyeOff,
    Play,
    RefreshCw,
    Search,
    Share2,
    Trash2,
    X,
    ZoomIn,
  } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../lib/api";
  import {
    isLocalComicSite,
    isMetadataOnlyChapterUrl,
    isTachibkCatalogSite,
  } from "../lib/comicFormats";
  import CbzDropZone from "../lib/components/CbzDropZone.svelte";
  import ChapterAccessBadge from "../lib/components/ChapterAccessBadge.svelte";
  import ChapterLockState from "../lib/components/ChapterLockState.svelte";
  import FlexShareModal from "../lib/components/FlexShareModal.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import SourceDiagnosticCard from "../lib/components/SourceDiagnosticCard.svelte";
  import {
    inferScanlationGroup,
    resolveFlexCardStrings,
    type FlexCardDictionary,
  } from "../lib/flexCard";
  import {
    computeUnderlyingDetailsState,
    type RectLike,
  } from "../lib/flexCardMotion";
  import {
    adaptiveOverlay,
    backdropFade,
    badgePop,
    collapseReveal,
    createOverlayGuard,
    popoverPop,
    pressable,
    viewReveal,
  } from "../lib/motion";
  import { deviceEnv } from "../lib/stores/deviceEnv.svelte";
  import { heroTransitionStore } from "../lib/stores/heroTransition.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { notificationsStore } from "../lib/stores/notifications.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import type {
    ChapterAccessState,
    ChapterRefView,
    FormattedAppError,
    MangaView,
  } from "../lib/types";

  let { id }: { id: number } = $props();

  function buildInstantPreview(targetId: number): MangaView | null {
    if (targetId < 0) {
      const resolvedId = libraryCache.getResolvedPendingId(targetId);
      if (resolvedId !== null) {
        return buildInstantPreview(resolvedId);
      }
      const pending = libraryCache.getPendingManga(targetId);
      const flightToken =
        heroTransitionStore.active?.mangaId === targetId
          ? heroTransitionStore.active.coverToken
          : null;
      if (!pending && !flightToken) return null;
      return {
        id: targetId,
        url: pending?.url ?? "",
        site: pending?.site ?? "",
        title: pending?.title ?? "",
        coverToken: pending?.coverToken ?? flightToken,
        hasNew: false,
        bookmarked: false,
        hidden: false,
        unreadCount: 0,
        isCompleted: false,
        readerModeOverride: null,
        readerSettings: null,
        detectedWebtoon: false,
        detectedLayout: null,
        latestChapterName: pending?.latestChapter ?? null,
        sourceId: null,
        canonicalUrl: null,
        altTitles: [],
        originalTitle: null,
        authors: [],
        artists: [],
        description: null,
        genres: pending?.genres ?? [],
        tags: [],
        status: pending?.status ?? null,
        language: null,
        availableLanguages: [],
        ageRating: null,
        scanlationGroup: null,
        chapters: [],
        progress: null,
      };
    }

    const cachedDetail = libraryCache.getMangaDetail(targetId);
    if (cachedDetail) return cachedDetail;
    const preview = libraryCache.getMangaPreview(targetId);
    const flightToken =
      heroTransitionStore.active?.mangaId === targetId
        ? heroTransitionStore.active.coverToken
        : null;
    if (!preview && !flightToken) return null;
    return {
      id: targetId,
      url: "",
      site: preview?.site ?? "",
      title: preview?.title ?? "",
      coverToken: preview?.coverToken ?? flightToken,
      hasNew: false,
      bookmarked: preview?.bookmarked ?? false,
      hidden: preview?.hidden ?? false,
      unreadCount: preview?.unreadCount ?? 0,
      isCompleted: preview?.isCompleted ?? false,
      readerModeOverride: null,
      readerSettings: null,
      detectedWebtoon: false,
      detectedLayout: null,
      latestChapterName: null,
      sourceId: null,
      canonicalUrl: null,
      altTitles: [],
      originalTitle: null,
      authors: [],
      artists: [],
      description: null,
      genres: [],
      tags: [],
      status: null,
      language: null,
      availableLanguages: [],
      ageRating: null,
      scanlationGroup: null,
      chapters: [],
      progress: null,
    };
  }

  let manga = $state<MangaView | null>(null);
  let loading = $state(true);
  let chaptersHydrating = $state(false);
  let refreshing = $state(false);
  let verifying = $state(false);
  let loggingIn = $state(false);
  let hiding = $state(false);
  let deleting = $state(false);
  let showDeleteModal = $state(false);
  let lockedModalChapter = $state<ChapterRefView | null>(null);
  let coverLightboxOpen = $state(false);
  let flexShareMounted = $state(false);
  let flexShareOpen = $state(false);
  let flexShareAnchorRect = $state<RectLike | null>(null);
  let flexShareAnchorRadius = $state(12);
  let detailsShellEl = $state<HTMLDivElement | null>(null);
  let detailsScrimEl = $state<HTMLDivElement | null>(null);
  let mangaCoverEl = $state<HTMLDivElement | null>(null);
  let coverFullLoaded = $state(false);
  let coverFullFailed = $state(false);
  let errorState = $state<FormattedAppError | null>(null);
  let refreshErrorState = $state<FormattedAppError | null>(null);
  let coverError = $state(false);
  let query = $state("");
  let jumpInput = $state("");
  let newestFirst = $state(true);
  let selectedChapterLang = $state<string>("auto");
  let selectedAccessFilter = $state<"all" | ChapterAccessState>("all");
  let descExpanded = $state(false);
  let tagsExpanded = $state(false);
  let titleMenuOpen = $state(false);
  let navigatingTag = $state<string | null>(null);
  let loadSeq = 0;
  const deleteModalGuard = createOverlayGuard(200);
  const lockModalGuard = createOverlayGuard(180);
  const coverLightboxGuard = createOverlayGuard(180);
  const activeMangaId = $derived(manga && manga.id > 0 ? manga.id : id);
  const isPendingManga = $derived(activeMangaId <= 0);
  const coverHiddenByHero = $derived(heroTransitionStore.isTargetHidden(id));
  const oneHandedMode = $derived(
    deviceEnv.isMobile ? settingsStore.value.accessibility.oneHandedMode : "default"
  );

  function normalizeHost(rawUrl: string): string {
    try {
      const normalized = rawUrl.includes("://") ? rawUrl : `https://${rawUrl}`;
      return new URL(normalized).hostname.replace(/^(www\.|m\.)/i, "").toLowerCase();
    } catch {
      return "";
    }
  }

  async function handleTagClick(tagLabel: string) {
    const clean = tagLabel.trim();
    if (!manga || !clean || navigatingTag) return;

    const rawUrl = (manga.canonicalUrl ?? manga.url ?? "").trim();
    const isWeb =
      !isLocalComicSite(manga.site) &&
      !isTachibkCatalogSite(manga.site) &&
      /^https?:\/\//i.test(rawUrl);

    if (!isWeb) {
      router.goSources(clean);
      return;
    }

    navigatingTag = clean;
    try {
      const parsed = new URL(rawUrl);
      const origin = parsed.origin;
      const mangaHost = normalizeHost(rawUrl);
      const siteKey = manga.site.trim().toLowerCase();

      const saved = await api.listSavedSources("all").catch(() => []);
      const matched =
        saved.find((s) => normalizeHost(s.baseUrl) === mangaHost) ??
        saved.find((s) => s.sourceKey.trim().toLowerCase() === siteKey) ??
        null;

      if (matched) {
        router.goBrowse(matched.baseUrl, undefined, false, matched.id, clean);
      } else {
        router.goBrowse(origin, undefined, false, undefined, clean);
      }
    } catch {
      router.goSources(clean);
    } finally {
      navigatingTag = null;
    }
  }

  onMount(() => {
    const unregisterBack = router.registerBackInterceptor(() => {
      if (flexShareOpen) {
        closeFlexShare();
        return true;
      }
      if (coverLightboxOpen) {
        coverLightboxOpen = false;
        return true;
      }
      if (lockedModalChapter) {
        lockedModalChapter = null;
        return true;
      }
      if (titleMenuOpen) {
        titleMenuOpen = false;
        return true;
      }
      if (showDeleteModal && !deleting) {
        showDeleteModal = false;
        return true;
      }
      return false;
    });
    const onDocPointerDown = (e: PointerEvent) => {
      if (!titleMenuOpen) return;
      if (e.target instanceof HTMLElement && e.target.closest("[data-title-menu-root]")) {
        return;
      }
      titleMenuOpen = false;
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (flexShareOpen) {
          closeFlexShare();
          return;
        }
        if (coverLightboxOpen) {
          coverLightboxOpen = false;
          return;
        }
        if (lockedModalChapter) {
          lockedModalChapter = null;
          return;
        }
        if (titleMenuOpen) {
          titleMenuOpen = false;
        }
      }
    };
    document.addEventListener("pointerdown", onDocPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      unregisterBack();
      document.removeEventListener("pointerdown", onDocPointerDown);
      window.removeEventListener("keydown", onKeyDown);
      handleFlexMorphProgress(0);
    };
  });

  function searchMangaInSources() {
    if (!manga) return;
    const title = manga.title.trim();
    titleMenuOpen = false;
    if (!title) return;
    router.goSources(title);
  }

  async function copyMangaTitle() {
    if (!manga) return;
    const title = manga.title.trim();
    titleMenuOpen = false;
    if (!title) return;
    try {
      await navigator.clipboard.writeText(title);
      toasts.push(t.mangaTitleCopiedToast, "success", 2000);
    } catch {
      toasts.push(t.mangaTitleCopiedToast, "info", 2000);
    }
  }

  const externalSourceUrl = $derived(() => {
    if (!manga || isLocalComicSite(manga.site)) return null;
    const raw = (manga.canonicalUrl ?? manga.url ?? "").trim();
    return /^https?:\/\//i.test(raw) ? raw : null;
  });

  function openCoverLightbox() {
    if (!manga?.coverToken || coverError || !coverLightboxGuard.canAct()) return;
    coverLightboxGuard.lock();
    coverFullLoaded = false;
    coverFullFailed = false;
    coverLightboxOpen = true;
  }

  function closeCoverLightbox() {
    if (!coverLightboxGuard.canAct()) return;
    coverLightboxGuard.lock();
    coverLightboxOpen = false;
  }

  function openDeleteModal() {
    if (isPendingManga || !deleteModalGuard.canAct()) return;
    deleteModalGuard.lock();
    showDeleteModal = true;
  }

  function closeDeleteModal() {
    if (deleting || !deleteModalGuard.canAct()) return;
    deleteModalGuard.lock();
    showDeleteModal = false;
  }

  function captureFlexAnchor(e?: MouseEvent): { rect: RectLike | null; radius: number } {
    const pickRect = (el: HTMLElement | null): { rect: RectLike; radius: number } | null => {
      if (!el) return null;
      const r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return null;
      const parsedRadius = Number.parseFloat(getComputedStyle(el).borderTopLeftRadius);
      return {
        rect: { left: r.left, top: r.top, width: r.width, height: r.height },
        radius: Number.isFinite(parsedRadius) && parsedRadius >= 0 ? parsedRadius : 12,
      };
    };

    // Prefer visible cover artwork as the shared-element FLIP origin; fall back to Share button.
    const coverHit = pickRect(mangaCoverEl);
    if (
      coverHit &&
      typeof window !== "undefined" &&
      coverHit.rect.top + coverHit.rect.height > 0 &&
      coverHit.rect.top < window.innerHeight
    ) {
      return coverHit;
    }

    const triggerHit = pickRect(e?.currentTarget instanceof HTMLElement ? e.currentTarget : null);
    if (triggerHit) return triggerHit;

    return { rect: coverHit?.rect ?? null, radius: coverHit?.radius ?? 12 };
  }

  function handleFlexMorphProgress(progress: number) {
    const state = computeUnderlyingDetailsState(progress);
    if (detailsShellEl) {
      if (state.active) {
        detailsShellEl.style.willChange = "transform";
        detailsShellEl.style.transform = state.transformCss;
        detailsShellEl.style.borderRadius = `${state.borderRadiusPx.toFixed(2)}px`;
      } else {
        detailsShellEl.style.transform = "";
        detailsShellEl.style.borderRadius = "";
        detailsShellEl.style.willChange = "";
      }
    }
    if (detailsScrimEl) {
      if (state.active) {
        detailsScrimEl.style.willChange = "opacity";
        detailsScrimEl.style.opacity = state.scrimOpacity.toFixed(4);
      } else {
        detailsScrimEl.style.opacity = "0";
        detailsScrimEl.style.willChange = "";
      }
    }
  }

  function openFlexShare(e?: MouseEvent) {
    if (!manga) return;
    titleMenuOpen = false;
    if (flexShareMounted) {
      // Mid-flight interruption: reverse closing spring seamlessly back to open (1)
      flexShareOpen = true;
      return;
    }
    const anchor = captureFlexAnchor(e);
    flexShareAnchorRect = anchor.rect;
    flexShareAnchorRadius = anchor.radius;
    flexShareMounted = true;
    flexShareOpen = true;
  }

  function closeFlexShare() {
    if (!flexShareMounted) return;
    flexShareOpen = false;
  }

  function finishCloseFlexShare() {
    if (flexShareOpen) return;
    flexShareMounted = false;
    flexShareAnchorRect = null;
    handleFlexMorphProgress(0);
  }

  const t = $derived(settingsStore.t);
  const ft = $derived(
    resolveFlexCardStrings(
      settingsStore.t as Partial<FlexCardDictionary>,
      settingsStore.value.language
    )
  );
  const chaptersReadCount = $derived(
    manga ? manga.chapters.filter((c) => c.read).length : 0
  );
  const resolvedScanlationGroup = $derived(
    manga ? inferScanlationGroup(manga.scanlationGroup, manga.chapters) : null
  );

  const combinedTags = $derived(() => {
    if (!manga) return [] as { label: string; isGenre: boolean }[];
    const seen = new Set<string>();
    const out: { label: string; isGenre: boolean }[] = [];
    for (const g of manga.genres) {
      const clean = g.trim();
      const key = clean.toLowerCase();
      if (clean && !seen.has(key)) {
        seen.add(key);
        out.push({ label: clean, isGenre: true });
      }
    }
    for (const tag of manga.tags) {
      const clean = tag.trim();
      const key = clean.toLowerCase();
      if (clean && !seen.has(key)) {
        seen.add(key);
        out.push({ label: clean, isGenre: false });
      }
    }
    return out;
  });

  async function refreshSilent(targetId: number, seq: number) {
    if (targetId <= 0 || refreshing) return;
    refreshing = true;
    try {
      const updated = await api.refreshManga(targetId);
      if (seq !== loadSeq) return;
      manga = updated;
      libraryCache.setMangaDetail(updated);
      coverError = false;
    } catch {
      // Silent background SWR refresh never spams error banners/toasts when offline.
    } finally {
      if (seq === loadSeq) {
        refreshing = false;
      }
    }
  }

  async function loadRealManga(realId: number, seq: number) {
    const cachedDetail = libraryCache.getMangaDetail(realId);
    const seed = buildInstantPreview(realId);
    if (seed) {
      manga = seed;
      loading = false;
      chaptersHydrating = !cachedDetail;
    } else {
      manga = null;
      loading = true;
      chaptersHydrating = false;
    }
    try {
      const loaded = await api.getManga(realId);
      if (seq !== loadSeq) return;
      manga = loaded;
      libraryCache.setMangaDetail(loaded);
      loading = false;
      chaptersHydrating = false;
      if (libraryCache.consumeNeedsBackgroundRefresh(realId)) {
        void refreshSilent(realId, seq);
      }
    } catch (err) {
      if (seq !== loadSeq) return;
      if (!manga) {
        errorState = formatAppError(err, settingsStore.value.language);
      } else {
        refreshErrorState = formatAppError(err, settingsStore.value.language);
      }
    } finally {
      if (seq === loadSeq) {
        loading = false;
        chaptersHydrating = false;
      }
    }
  }

  async function load(targetId: number) {
    const seq = ++loadSeq;
    errorState = null;
    refreshErrorState = null;
    coverError = false;
    showDeleteModal = false;
    lockedModalChapter = null;
    selectedAccessFilter = "all";
    coverLightboxOpen = false;
    flexShareOpen = false;
    flexShareMounted = false;
    flexShareAnchorRect = null;
    handleFlexMorphProgress(0);
    coverFullLoaded = false;
    coverFullFailed = false;
    descExpanded = false;
    tagsExpanded = false;

    if (targetId < 0) {
      const alreadyResolved = libraryCache.getResolvedPendingId(targetId);
      if (alreadyResolved !== null) {
        await loadRealManga(alreadyResolved, seq);
        return;
      }

      const pending = libraryCache.getPendingManga(targetId);
      if (!pending) {
        router.goHome();
        return;
      }

      const seed = buildInstantPreview(targetId);
      if (seed) {
        manga = seed;
        loading = false;
        chaptersHydrating = true;
      } else {
        manga = null;
        loading = true;
        chaptersHydrating = false;
      }

      try {
        const res = await api.resolveUrl(pending.url);
        if (seq !== loadSeq) return;
        if (res.kind === "catalog" && res.catalog) {
          router.goBrowse(res.catalog.url, res.catalog, true, res.catalog.sourceId ?? undefined);
          return;
        }
        if (res.manga) {
          libraryCache.setMangaDetail(res.manga);
          libraryCache.bindPendingResolvedId(targetId, res.manga.id);
          if (res.startAt) {
            router.goReader(res.manga.id, res.startAt.url);
            return;
          }
          manga = res.manga;
          coverError = false;
        } else {
          refreshErrorState = formatAppError(
            new Error("Manga details could not be loaded."),
            settingsStore.value.language
          );
        }
      } catch (err) {
        if (seq !== loadSeq) return;
        const formatted = formatAppError(err, settingsStore.value.language);
        if (manga) {
          refreshErrorState = formatted;
        } else {
          errorState = formatted;
        }
      } finally {
        if (seq === loadSeq) {
          loading = false;
          chaptersHydrating = false;
        }
      }
      return;
    }

    await loadRealManga(targetId, seq);
  }

  async function refresh() {
    if (refreshing || activeMangaId <= 0) return;
    const targetId = activeMangaId;
    const seq = ++loadSeq;
    refreshing = true;
    refreshErrorState = null;
    try {
      const updated = await api.refreshManga(targetId);
      if (seq !== loadSeq) return;
      manga = updated;
      libraryCache.setMangaDetail(updated);
      coverError = false;
      toasts.push(t.toastChaptersUpdated, "success");
    } catch (err) {
      if (seq === loadSeq) {
        const f = formatAppError(err, settingsStore.value.language);
        refreshErrorState = f;
        toasts.push(f.detail || f.title, "error");
      }
    } finally {
      refreshing = false;
    }
  }

  async function handleManualVerify(targetUrl: string) {
    if (!targetUrl || verifying) return;
    verifying = true;
    try {
      toasts.push(t.toastOpeningVerify, "info", 4500);
      await api.openManualVerification(targetUrl);
      toasts.push(t.toastVerifyDone, "success");
      refreshErrorState = null;
      if (manga && !isPendingManga) {
        await refresh();
      } else {
        await load(id);
      }
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      if (manga) refreshErrorState = f;
      else errorState = f;
      toasts.push(f.detail || f.title, "error");
    } finally {
      verifying = false;
    }
  }

  async function handleBrowserLogin(targetUrl: string) {
    if (!targetUrl || loggingIn) return;
    loggingIn = true;
    try {
      toasts.push(t.errActionOpeningLogin, "info", 4500);
      const outcome = await api.openBrowserLoginSession(targetUrl);
      if (outcome.cookiesSynced) {
        toasts.push(t.toastLoginSynced, "success");
        refreshErrorState = null;
        if (manga && !isPendingManga) {
          await refresh();
        } else {
          await load(id);
        }
      } else {
        toasts.push(t.toastLoginExternalOpened, "info", 4500);
      }
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      if (manga) refreshErrorState = f;
      else errorState = f;
      toasts.push(f.detail || f.title, "error");
    } finally {
      loggingIn = false;
    }
  }

  async function handleOpenExternal(targetUrl: string) {
    if (!targetUrl) return;
    try {
      await api.openExternalUrl(targetUrl);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
    }
  }

  $effect(() => {
    void load(id);
  });

  const chapterLanguages = $derived(() => {
    if (!manga) return [];
    const set = new Set<string>();
    for (const c of manga.chapters) {
      if (c.language && c.language.trim()) {
        set.add(c.language.trim().toLowerCase());
      }
    }
    return Array.from(set).sort();
  });

  const activeChapterLang = $derived(() => {
    const langs = chapterLanguages();
    if (langs.length <= 1) return "all";
    if (selectedChapterLang !== "auto") return selectedChapterLang;
    const uiLang = settingsStore.value.language.toLowerCase();
    if (langs.includes(uiLang)) return uiLang;
    if (langs.includes("en")) return "en";
    return "all";
  });

  function chapterAccessOf(chapter: ChapterRefView): ChapterAccessState {
    return chapter.accessState ?? "free";
  }

  const langFilteredChapters = $derived(() => {
    if (!manga) return [] as ChapterRefView[];
    const lang = activeChapterLang();
    return lang === "all"
      ? manga.chapters
      : manga.chapters.filter((c) => (c.language ?? "").toLowerCase() === lang);
  });

  const accessCounts = $derived(() => {
    const list = langFilteredChapters();
    let free = 0;
    let waitFree = 0;
    let locked = 0;
    for (const c of list) {
      const state = chapterAccessOf(c);
      if (state === "locked") locked += 1;
      else if (state === "wait_free") waitFree += 1;
      else free += 1;
    }
    return {
      all: list.length,
      free,
      wait_free: waitFree,
      locked,
      hasNonFree: waitFree > 0 || locked > 0,
    };
  });

  const filteredChapters = $derived(() => {
    const langFiltered = langFilteredChapters();
    const accessFiltered =
      selectedAccessFilter === "all"
        ? langFiltered
        : langFiltered.filter((c) => chapterAccessOf(c) === selectedAccessFilter);
    const q = query.trim().toLowerCase();
    const list = q
      ? accessFiltered.filter(
          (c) =>
            c.name.toLowerCase().includes(q) ||
            (c.number !== null && String(c.number).includes(q)) ||
            (c.volume !== null && c.volume.toLowerCase().includes(q)) ||
            (c.scanlationGroup !== null && c.scanlationGroup.toLowerCase().includes(q))
        )
      : accessFiltered;
    return newestFirst ? [...list].reverse() : list;
  });

  function normUrl(u: string): string {
    return u.endsWith("/") ? u.slice(0, -1) : u;
  }

  function findFreeNeighbors(target: ChapterRefView): {
    prevFree: ChapterRefView | null;
    nextFree: ChapterRefView | null;
  } {
    if (!manga) return { prevFree: null, nextFree: null };
    const chapters = manga.chapters;
    const normTarget = normUrl(target.url);
    const pos = chapters.findIndex((c) => normUrl(c.url) === normTarget);
    if (pos < 0) return { prevFree: null, nextFree: null };

    let prevFree: ChapterRefView | null = null;
    for (let i = pos - 1; i >= 0; i -= 1) {
      const cand = chapters[i];
      if (
        cand &&
        !isMetadataOnlyChapterUrl(cand.url) &&
        chapterAccessOf(cand) === "free"
      ) {
        prevFree = cand;
        break;
      }
    }

    let nextFree: ChapterRefView | null = null;
    for (let i = pos + 1; i < chapters.length; i += 1) {
      const cand = chapters[i];
      if (
        cand &&
        !isMetadataOnlyChapterUrl(cand.url) &&
        chapterAccessOf(cand) === "free"
      ) {
        nextFree = cand;
        break;
      }
    }

    return { prevFree, nextFree };
  }

  function openLockModal(chapter: ChapterRefView) {
    if (!lockModalGuard.canAct()) return;
    lockModalGuard.lock();
    lockedModalChapter = chapter;
  }

  function closeLockModal() {
    if (!lockModalGuard.canAct()) return;
    lockModalGuard.lock();
    lockedModalChapter = null;
  }

  function openChapter(chapter: ChapterRefView) {
    if (!manga) return;
    if (isMetadataOnlyChapterUrl(chapter.url)) {
      toasts.push(t.tachibkCatalogChapterNoFilesToast, "info", 3200);
      return;
    }
    if (chapterAccessOf(chapter) === "locked") {
      openLockModal(chapter);
      return;
    }
    const isCurrent =
      manga.progress !== null && normUrl(manga.progress.chapterUrl) === normUrl(chapter.url);
    router.goReader(
      manga.id,
      chapter.url,
      isCurrent ? manga.progress?.scrollRatio ?? 0 : 0,
      isCurrent ? manga.progress?.pageIndex ?? 0 : 0
    );
  }

  function navigateToChapterUrl(targetUrl: string) {
    if (!manga) return;
    lockedModalChapter = null;
    const match = manga.chapters.find((c) => normUrl(c.url) === normUrl(targetUrl));
    if (match) {
      openChapter(match);
      return;
    }
    router.goReader(manga.id, targetUrl, 0, 0);
  }

  function startPrimary() {
    if (!manga || manga.chapters.length === 0) return;
    if (manga.progress) {
      if (isMetadataOnlyChapterUrl(manga.progress.chapterUrl)) {
        toasts.push(t.tachibkCatalogChapterNoFilesToast, "info", 3200);
        return;
      }
      const matchedProgress = manga.chapters.find(
        (c) => normUrl(c.url) === normUrl(manga!.progress!.chapterUrl)
      );
      if (matchedProgress && chapterAccessOf(matchedProgress) === "locked") {
        openLockModal(matchedProgress);
        return;
      }
      router.goReader(
        manga.id,
        manga.progress.chapterUrl,
        manga.progress.scrollRatio,
        manga.progress.pageIndex
      );
    } else {
      const firstReadable =
        manga.chapters.find(
          (c) => !isMetadataOnlyChapterUrl(c.url) && chapterAccessOf(c) === "free"
        ) ?? manga.chapters.find((c) => !isMetadataOnlyChapterUrl(c.url));
      if (!firstReadable) {
        toasts.push(t.tachibkCatalogChapterNoFilesToast, "info", 3200);
        return;
      }
      openChapter(firstReadable);
    }
  }

  function handleQuickJump() {
    if (!manga || manga.chapters.length === 0) return;
    const raw = jumpInput.trim();
    if (!raw) return;
    const parsedNum = Number(raw);
    const target =
      Number.isFinite(parsedNum)
        ? manga.chapters.find((c) => c.number === parsedNum) ??
          manga.chapters.find(
            (c) => c.number !== null && Math.floor(c.number) === Math.floor(parsedNum)
          ) ??
          manga.chapters.find((c) => c.name.toLowerCase().includes(raw.toLowerCase()))
        : manga.chapters.find((c) => c.name.toLowerCase().includes(raw.toLowerCase()));

    if (!target) {
      toasts.push(t.quickJumpNotFound(raw), "info", 2200);
      return;
    }
    jumpInput = "";
    openChapter(target);
  }

  async function toggleBookmark() {
    if (!manga || manga.id <= 0) return;
    try {
      const next = await api.toggleBookmark(manga.id);
      manga = { ...manga, bookmarked: next };
      libraryCache.setMangaDetail(manga);
      toasts.push(next ? t.toastBookmarkAdded : t.toastBookmarkRemoved, "success", 1800);
    } catch {
      toasts.push(t.toastHistoryUpdateFailed, "error");
    }
  }

  async function hideManga() {
    if (!manga || manga.id <= 0 || hiding) return;
    hiding = true;
    try {
      if (manga.hidden) {
        await api.setMangaHidden(manga.id, "unhide");
        manga = { ...manga, hidden: false };
        libraryCache.setMangaDetail(manga);
        void notificationsStore.refresh();
        toasts.push(t.toastMangaUnhidden(manga.title), "success", 2400);
      } else {
        await api.setMangaHidden(manga.id, "hide");
        libraryCache.removeMangaDetail(manga.id);
        void notificationsStore.refresh();
        toasts.push(t.toastMangaHidden, "info", 2800);
        router.goHome();
      }
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error");
    } finally {
      hiding = false;
    }
  }

  async function confirmDeleteManga() {
    if (!manga || manga.id <= 0 || deleting) return;
    deleting = true;
    try {
      await api.deleteMangaPermanently(manga.id);
      libraryCache.removeMangaDetail(manga.id);
      void notificationsStore.refresh();
      showDeleteModal = false;
      toasts.push(t.toastMangaDeleted, "info", 2800);
      router.goHome();
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error");
    } finally {
      deleting = false;
    }
  }
</script>

<div
  bind:this={detailsShellEl}
  data-manga-details-shell
  class="mx-auto flex w-full max-w-5xl flex-col gap-6 px-5 py-6 sm:px-8 sm:py-8"
  style="transform-origin: center top;"
>
  <!-- Single-row fixed-height top bar: prevents 1-row->2-row vertical shift during Hero cover flight
       and aligns the Back button with the active One-Handed thumb side (left or right). -->
  <div
    class="flex min-h-[38px] flex-nowrap items-center justify-between gap-2 {oneHandedMode === 'right'
      ? 'flex-row-reverse'
      : ''}"
  >
    <button
      type="button"
      use:pressable
      onclick={() => {
        if (!router.goBack()) router.goHome();
      }}
      class="btn-3d btn-3d-subtle inline-flex min-h-[38px] shrink-0 items-center gap-1.5 rounded-xl px-3 py-1.5 text-sm font-medium"
      style="color: var(--text-muted);"
    >
      <ArrowLeft size={16} />
      <span>{t.back}</span>
    </button>

    {#if manga}
      <div class="flex shrink-0 items-center gap-1.5 sm:gap-2 {oneHandedMode === 'right' ? 'flex-row-reverse' : ''}">
        {#if isLocalComicSite(manga.site)}
          <CbzDropZone
            compact
            targetMangaId={manga.id}
            onImported={(updated) => {
              manga = updated;
              libraryCache.setMangaDetail(updated);
              coverError = false;
            }}
          />
        {:else}
          <button
            type="button"
            use:pressable
            onclick={refresh}
            disabled={refreshing || isPendingManga}
            title={refreshing ? t.refreshing : t.refreshChapters}
            aria-label={refreshing ? t.refreshing : t.refreshChapters}
            class="btn-3d btn-3d-surface inline-flex min-h-[38px] items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-xs font-medium disabled:opacity-50 sm:px-3"
          >
            <RefreshCw size={14} class={refreshing ? "animate-spin" : ""} />
            <span class="hidden sm:inline">{refreshing ? t.refreshing : t.refreshChapters}</span>
          </button>
        {/if}
        <button
          type="button"
          use:pressable
          onclick={hideManga}
          disabled={hiding || isPendingManga}
          title={manga.hidden ? t.unhideMangaBtn : t.hideMangaBtn}
          aria-label={manga.hidden ? t.unhideMangaBtn : t.hideMangaBtn}
          class="btn-3d btn-3d-surface inline-flex min-h-[38px] items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-xs font-medium disabled:opacity-50 sm:px-3"
          style="color: {manga.hidden ? 'var(--accent)' : 'var(--text-muted)'};"
        >
          {#if manga.hidden}
            <Eye size={14} />
            <span class="hidden sm:inline">{t.unhideMangaBtn}</span>
          {:else}
            <EyeOff size={14} />
            <span class="hidden sm:inline">{t.hideMangaBtn}</span>
          {/if}
        </button>
        <button
          type="button"
          use:pressable
          onclick={openDeleteModal}
          disabled={isPendingManga}
          title={t.deleteMangaBtn}
          aria-label={t.deleteMangaBtn}
          class="btn-3d btn-3d-surface inline-flex min-h-[38px] items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-xs font-medium disabled:opacity-50 sm:px-3"
          style="color: var(--danger);"
        >
          <Trash2 size={14} />
          <span class="hidden sm:inline">{t.deleteMangaBtn}</span>
        </button>
      </div>
    {/if}
  </div>

  {#if loading}
    <section
      class="surface-card relative flex flex-col gap-5 overflow-hidden rounded-2xl p-4 sm:flex-row sm:gap-6 sm:p-6"
    >
      <div class="relative z-10 flex items-start gap-4 sm:block sm:shrink-0">
        <div
          data-hero-cover-target="manga-{id}"
          class="aspect-[3/4] w-28 shrink-0 rounded-xl border shadow-md sm:h-60 sm:w-44 {coverHiddenByHero
            ? ''
            : 'animate-pulse'}"
          style="background-color: var(--surface-hover); border-color: var(--border); opacity: {coverHiddenByHero
            ? 0
            : 1};"
        ></div>
        <div class="flex flex-1 flex-col gap-2.5 pt-1 sm:hidden">
          <div class="h-5 w-4/5 animate-pulse rounded" style="background-color: var(--surface-hover);"></div>
          <div class="h-3.5 w-1/2 animate-pulse rounded" style="background-color: var(--surface-hover);"></div>
        </div>
      </div>
      <div class="hidden flex-1 flex-col gap-3 pt-2 sm:flex">
        <div class="h-7 w-2/3 animate-pulse rounded" style="background-color: var(--surface-hover);"></div>
        <div class="h-4 w-1/3 animate-pulse rounded" style="background-color: var(--surface-hover);"></div>
        <div class="mt-2 h-16 w-full animate-pulse rounded-xl" style="background-color: var(--surface-hover);"></div>
      </div>
    </section>
  {:else if errorState}
    <SourceDiagnosticCard
      error={errorState}
      fallbackUrl={manga?.url}
      {verifying}
      {loggingIn}
      onRetry={() => void load(id)}
      onVerify={(u) => void handleManualVerify(u)}
      onLogin={(u) => void handleBrowserLogin(u)}
      onOpenExternal={(u) => void handleOpenExternal(u)}
      onOpenNetworkSettings={() => router.goSettings("network")}
    />
  {:else if manga}
    <div class="flex flex-col gap-6">
      {#if refreshErrorState}
        <div transition:collapseReveal|local>
          <SourceDiagnosticCard
            compact
            error={refreshErrorState}
            fallbackUrl={manga.url}
            {verifying}
            {loggingIn}
            onRetry={() => (isPendingManga ? void load(id) : void refresh())}
            onVerify={(u) => void handleManualVerify(u)}
            onLogin={(u) => void handleBrowserLogin(u)}
            onOpenExternal={(u) => void handleOpenExternal(u)}
            onOpenNetworkSettings={() => router.goSettings("network")}
          />
        </div>
      {/if}
    <!-- Editorial Mobile-First & Desktop Series Hero -->
    <section
      class="surface-card relative flex flex-col gap-5 overflow-hidden rounded-2xl p-4 sm:flex-row sm:gap-6 sm:p-6"
      style="contain: layout style;"
    >
      <!-- Zero-cost GPU ambient tint (replaces full-bleed blur-2xl image shader that caused open stutter) -->
      <div
        class="pointer-events-none absolute inset-0"
        aria-hidden="true"
        style="background: radial-gradient(56% 90% at 12% 20%, color-mix(in srgb, var(--accent) 8%, transparent), transparent 72%);"
      ></div>

      <!-- Mobile compact top strip (cover + primary headline side-by-side); stacks as left column on sm+ -->
      <div class="relative z-10 flex items-start gap-4 sm:block sm:shrink-0">
        <div
          bind:this={mangaCoverEl}
          data-hero-cover-target="manga-{id}"
          class="group relative aspect-[3/4] w-28 shrink-0 overflow-hidden rounded-xl border shadow-md sm:h-60 sm:w-44"
          style="background-color: var(--surface-subtle); border-color: var(--border); opacity: {coverHiddenByHero
            ? 0
            : 1};"
        >
          {#if manga.coverToken && !coverError}
            <button
              type="button"
              onclick={openCoverLightbox}
              title={t.viewOriginalCover}
              aria-label={t.viewOriginalCover}
              class="relative block h-full w-full cursor-zoom-in overflow-hidden text-left focus:outline-none"
            >
              <img
                src={imgProxyUrl(manga.coverToken)}
                alt={manga.title}
                decoding="sync"
                onerror={() => {
                  coverError = true;
                }}
                class="h-full w-full object-cover transition-transform duration-200 ease-out group-hover:scale-[1.03]"
              />
              <span
                class="pointer-events-none absolute right-1.5 bottom-1.5 inline-flex h-6 w-6 items-center justify-center rounded-lg bg-black/55 text-white opacity-0 backdrop-blur-sm transition-opacity duration-150 group-hover:opacity-100"
                aria-hidden="true"
              >
                <ZoomIn size={13} />
              </span>
            </button>
          {:else}
            <div class="flex h-full w-full items-center justify-center" style="color: var(--text-muted);">
              <BookOpen size={34} strokeWidth={1.5} />
            </div>
          {/if}
        </div>

        <!-- Mobile-only side header summary beside cover so zero wasted horizontal space on phones -->
        <div
          class="hero-emerge flex min-w-0 flex-1 flex-col gap-1.5 sm:hidden"
        >
          <div class="flex flex-wrap items-center gap-1.5">
            <span
              class="rounded-md px-2 py-0.5 text-[11px] font-semibold"
              style="background-color: {isTachibkCatalogSite(manga.site)
                ? 'var(--accent-soft)'
                : 'var(--surface-hover)'}; color: {isTachibkCatalogSite(manga.site)
                ? 'var(--accent)'
                : 'var(--text-muted)'};"
            >
              {isTachibkCatalogSite(manga.site)
                ? t.tachibkCatalogSiteBadge
                : isLocalComicSite(manga.site)
                  ? t.cbzLocalBadge
                  : manga.site}
            </span>
            {#if manga.unreadCount > 0}
              <span
                class="rounded-full px-2 py-0.5 text-[10px] font-semibold"
                style="background-color: var(--accent-soft); color: var(--accent);"
              >
                {t.unreadBadge(manga.unreadCount)}
              </span>
            {:else if manga.isCompleted}
              <span
                class="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold"
                style="background-color: rgba(16, 185, 129, 0.14); color: #10b981;"
              >
                <CheckCircle2 size={10} />
                {t.badgeCompleted}
              </span>
            {/if}
          </div>

          <div class="relative" data-title-menu-root>
            <button
              type="button"
              onclick={() => {
                titleMenuOpen = !titleMenuOpen;
              }}
              aria-expanded={titleMenuOpen}
              class="group inline-flex max-w-full items-start gap-1 rounded-lg text-left transition-opacity hover:opacity-85"
            >
              <h1 class="text-lg font-bold leading-snug tracking-tight group-hover:underline">
                {manga.title}
              </h1>
              <ChevronDown
                size={15}
                class="mt-1 shrink-0 opacity-60 transition-transform duration-150 {titleMenuOpen ? 'rotate-180' : ''}"
              />
            </button>

            {#if titleMenuOpen}
              <div
                transition:popoverPop|local={{ duration: 140, y: -4 }}
                role="menu"
                class="absolute top-full left-0 z-30 mt-1.5 flex w-56 flex-col gap-1 rounded-xl border p-1.5 shadow-lg"
                style="background-color: var(--surface-elevated); border-color: var(--border); will-change: transform, opacity;"
              >
                <button
                  type="button"
                  role="menuitem"
                  use:pressable
                  onclick={searchMangaInSources}
                  class="btn-3d btn-3d-subtle flex min-h-[40px] w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-semibold"
                  style="background-color: var(--accent-soft); border-color: transparent; color: var(--accent);"
                >
                  <Search size={14} class="shrink-0" />
                  <span>{t.mangaTitleSearchInSources}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  use:pressable
                  onclick={() => void copyMangaTitle()}
                  class="btn-3d btn-3d-subtle flex min-h-[38px] w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium"
                  style="background-color: var(--surface); border-color: transparent; color: var(--text);"
                >
                  <Copy size={13} class="shrink-0" style="color: var(--text-muted);" />
                  <span>{t.mangaTitleCopyTitle}</span>
                </button>
              </div>
            {/if}
          </div>
          {#if manga.originalTitle && manga.originalTitle.toLowerCase() !== manga.title.toLowerCase()}
            <div class="line-clamp-1 text-[11px] font-medium" style="color: var(--text-muted);">
              {manga.originalTitle}
            </div>
          {/if}
          <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[11px]" style="color: var(--text-muted);">
            <span>{t.chapterCount(manga.chapters.length)}</span>
            {#if manga.status}
              <span class="capitalize">· {manga.status}</span>
            {/if}
          </div>
        </div>
      </div>

      <div class="hero-emerge relative z-10 flex min-w-0 flex-1 flex-col justify-between gap-4">
        <div class="flex flex-col gap-2">
          <!-- Desktop/Tablet headline block (hidden on <640px since rendered beside cover above) -->
          <div class="hidden flex-col gap-2 sm:flex">
            <div class="flex flex-wrap items-center gap-2">
              <span
                class="rounded-md px-2 py-0.5 text-xs font-medium"
                style="background-color: {isTachibkCatalogSite(manga.site)
                  ? 'var(--accent-soft)'
                  : 'var(--surface-hover)'}; color: {isTachibkCatalogSite(manga.site)
                  ? 'var(--accent)'
                  : 'var(--text-muted)'};"
              >
                {isTachibkCatalogSite(manga.site)
                  ? t.tachibkCatalogSiteBadge
                  : isLocalComicSite(manga.site)
                    ? t.cbzLocalBadge
                    : manga.site}
              </span>
              <span class="text-xs" style="color: var(--text-muted);">
                {t.chapterCount(manga.chapters.length)}
              </span>
              {#if manga.unreadCount > 0}
                <span
                  class="rounded-full px-2 py-0.5 text-[11px] font-semibold"
                  style="background-color: var(--accent-soft); color: var(--accent);"
                >
                  {t.unreadBadge(manga.unreadCount)}
                </span>
              {:else if manga.isCompleted}
                <span
                  class="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-semibold"
                  style="background-color: rgba(16, 185, 129, 0.14); color: #10b981;"
                >
                  <CheckCircle2 size={11} />
                  {t.badgeCompleted}
                </span>
              {/if}
            </div>

            <div class="relative inline-block max-w-full" data-title-menu-root>
              <button
                type="button"
                onclick={() => {
                  titleMenuOpen = !titleMenuOpen;
                }}
                aria-expanded={titleMenuOpen}
                class="group inline-flex max-w-full items-center gap-1.5 rounded-lg text-left transition-opacity hover:opacity-85"
              >
                <h1 class="text-2xl font-bold leading-tight tracking-tight group-hover:underline">
                  {manga.title}
                </h1>
                <ChevronDown
                  size={17}
                  class="mt-0.5 shrink-0 opacity-60 transition-transform duration-150 {titleMenuOpen ? 'rotate-180' : ''}"
                />
              </button>

              {#if titleMenuOpen}
                <div
                  transition:popoverPop|local={{ duration: 140, y: -4 }}
                  role="menu"
                  class="absolute top-full left-0 z-30 mt-1.5 flex w-60 flex-col gap-1 rounded-xl border p-1.5 shadow-lg"
                  style="background-color: var(--surface-elevated); border-color: var(--border); will-change: transform, opacity;"
                >
                  <button
                    type="button"
                    role="menuitem"
                    use:pressable
                    onclick={searchMangaInSources}
                    class="btn-3d btn-3d-subtle flex min-h-[38px] w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-semibold"
                    style="background-color: var(--accent-soft); border-color: transparent; color: var(--accent);"
                  >
                    <Search size={14} class="shrink-0" />
                    <span>{t.mangaTitleSearchInSources}</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    use:pressable
                    onclick={() => void copyMangaTitle()}
                    class="btn-3d btn-3d-subtle flex min-h-[36px] w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium"
                    style="background-color: var(--surface); border-color: transparent; color: var(--text);"
                  >
                    <Copy size={13} class="shrink-0" style="color: var(--text-muted);" />
                    <span>{t.mangaTitleCopyTitle}</span>
                  </button>
                </div>
              {/if}
            </div>
            {#if manga.originalTitle && manga.originalTitle.toLowerCase() !== manga.title.toLowerCase()}
              <div class="text-xs font-medium" style="color: var(--text-muted);">
                {manga.originalTitle}
              </div>
            {/if}
          </div>
          {#if manga.altTitles.length > 0}
            <div class="text-xs leading-relaxed" style="color: var(--text-muted);">
              <span class="font-semibold">{t.mangaAltTitlesLabel}:</span>
              {manga.altTitles.slice(0, 4).join(" · ")}
            </div>
          {/if}

          <div
            class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs"
            style="color: var(--text-muted);"
          >
            {#if manga.authors.length > 0}
              <span>
                <strong style="color: var(--text);">{t.mangaAuthorsLabel}:</strong>
                {manga.authors.join(", ")}
              </span>
            {/if}
            {#if manga.artists.length > 0 && manga.artists.join(",") !== manga.authors.join(",")}
              <span>
                <strong style="color: var(--text);">{t.mangaArtistsLabel}:</strong>
                {manga.artists.join(", ")}
              </span>
            {/if}
            {#if manga.status}
              <span
                class="hidden rounded-md px-2 py-0.5 text-[11px] font-semibold capitalize sm:inline-flex"
                style="background-color: var(--surface-subtle); color: var(--text);"
              >
                {t.mangaStatusLabel}: {manga.status}
              </span>
            {/if}
            {#if manga.ageRating}
              <span
                class="inline-flex rounded-md px-2 py-0.5 text-[11px] font-semibold uppercase"
                style="background-color: var(--surface-subtle); color: var(--text-muted);"
              >
                {t.mangaAgeRatingLabel}: {manga.ageRating}
              </span>
            {/if}
            {#if manga.scanlationGroup}
              <span>
                <strong style="color: var(--text);">{t.mangaScanlationGroupLabel}:</strong>
                {manga.scanlationGroup}
              </span>
            {/if}
          </div>

          {#if manga.description}
            <div class="flex flex-col items-start gap-1">
              <div
                class="w-full overflow-hidden transition-[max-height] duration-200 ease-out"
                style="max-height: {descExpanded ? '2400px' : '5.5rem'};"
              >
                <p
                  class="{descExpanded ? '' : 'line-clamp-4'} text-xs leading-relaxed whitespace-pre-line"
                  style="color: var(--text-muted);"
                >
                  {manga.description}
                </p>
              </div>
              {#if manga.description.length > 260}
                <button
                  type="button"
                  onclick={() => {
                    descExpanded = !descExpanded;
                  }}
                  class="gpu-press text-[11px] font-semibold hover:underline"
                  style="color: var(--accent);"
                >
                  {descExpanded ? t.showLessDesc : t.readMoreDesc}
                </button>
              {/if}
            </div>
          {/if}

          {#if combinedTags().length > 0}
            {@const allTags = combinedTags()}
            {@const visibleTags = tagsExpanded ? allTags : allTags.slice(0, 24)}
            <div class="flex flex-wrap items-center gap-1.5 pt-0.5">
              {#each visibleTags as item (item.label)}
                {@const isBusyTag = navigatingTag === item.label}
                <button
                  type="button"
                  use:pressable
                  disabled={navigatingTag !== null}
                  onclick={() => void handleTagClick(item.label)}
                  class="pill-3d inline-flex items-center rounded-lg border px-2.5 py-0.5 text-[11px] disabled:opacity-60 {item.isGenre
                    ? 'font-semibold'
                    : 'font-medium'}"
                  style="background-color: {item.isGenre
                    ? 'var(--accent-soft)'
                    : 'var(--surface-subtle)'}; border-color: {item.isGenre
                    ? 'color-mix(in srgb, var(--accent) 32%, transparent)'
                    : 'var(--border)'}; color: {item.isGenre
                    ? 'var(--accent)'
                    : 'var(--text)'}; opacity: {isBusyTag ? 0.65 : 1};"
                >
                  {item.label}
                </button>
              {/each}
              {#if allTags.length > 24}
                <button
                  type="button"
                  use:pressable
                  onclick={() => {
                    tagsExpanded = !tagsExpanded;
                  }}
                  class="pill-3d rounded-lg border px-2.5 py-0.5 text-[11px] font-semibold"
                  style="border-color: var(--border); background-color: var(--surface); color: var(--accent);"
                >
                  {tagsExpanded ? t.showLessTags : t.showMoreTags(allTags.length - 24)}
                </button>
              {/if}
            </div>
          {/if}

          {#if externalSourceUrl()}
            {@const extUrl = externalSourceUrl()!}
            <button
              type="button"
              onclick={() => void handleOpenExternal(extUrl)}
              title={t.mangaOpenExternalSourceTooltip}
              class="hero-emerge gpu-press inline-flex max-w-full items-center gap-1.5 self-start rounded-lg px-1.5 py-1 text-left text-[11px] font-medium hover:underline hover:opacity-100"
              style="--stagger-delay: 130ms; color: var(--accent);"
            >
              <ExternalLink size={12} class="shrink-0" />
              <span class="truncate">{extUrl}</span>
            </button>
          {:else}
            <div
              class="hero-emerge truncate text-[11px] opacity-75"
              style="--stagger-delay: 130ms; color: var(--text-muted);"
            >
              {manga.canonicalUrl ?? manga.url}
            </div>
          {/if}
        </div>

        <!-- Primary Action Bar: Full-width thumb CTA on mobile, inline row on sm+ -->
        <div
          class="hero-emerge flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center sm:gap-3"
          style="--stagger-delay: 150ms;"
        >
          <button
            type="button"
            use:pressable
            onclick={startPrimary}
            disabled={manga.chapters.length === 0}
            class="btn-3d btn-3d-accent inline-flex min-h-[46px] w-full items-center justify-center gap-2 rounded-xl px-5 py-2.5 text-sm font-semibold disabled:opacity-45 sm:min-h-[42px] sm:w-auto"
          >
            <Play size={16} fill="currentColor" />
            <span class="truncate">
              {#if manga.progress}
                {t.continueChapter(manga.progress.chapterName)}
              {:else}
                {t.startReading}
              {/if}
            </span>
          </button>

          <div class="flex w-full items-center gap-2 sm:w-auto">
            <button
              type="button"
              use:pressable
              onclick={toggleBookmark}
              disabled={isPendingManga}
              class="btn-3d btn-3d-surface inline-flex min-h-[44px] flex-1 items-center justify-center gap-1.5 rounded-xl px-4 py-2.5 text-sm font-medium disabled:opacity-45 sm:min-h-[42px] sm:flex-initial"
              style="border-color: {manga.bookmarked
                ? 'var(--accent)'
                : 'var(--border-strong)'}; background-color: {manga.bookmarked
                ? 'var(--accent-soft)'
                : 'var(--surface)'}; color: {manga.bookmarked
                ? 'var(--accent)'
                : 'var(--text)'};"
            >
              {#key manga.bookmarked}
                <span in:badgePop|local={{ duration: 160, start: 0.65 }} class="inline-flex">
                  <Bookmark size={15} fill={manga.bookmarked ? "currentColor" : "none"} />
                </span>
              {/key}
              <span>{manga.bookmarked ? t.bookmarkedLabel : t.bookmarkAdd}</span>
            </button>

            <button
              type="button"
              use:pressable
              onclick={openFlexShare}
              title={ft.flexCardModalTitle}
              aria-label={ft.flexCardShareBtn}
              class="btn-3d btn-3d-surface inline-flex min-h-[44px] flex-1 items-center justify-center gap-1.5 rounded-xl px-4 py-2.5 text-sm font-medium sm:min-h-[42px] sm:flex-initial"
            >
              <Share2 size={15} />
              <span>{ft.flexCardShareBtn}</span>
            </button>

            {#if manga.progress && manga.chapters.length > 0 && !isTachibkCatalogSite(manga.site)}
              <button
                type="button"
                use:pressable
                onclick={() => {
                  if (!manga) return;
                  const firstReadable =
                    manga.chapters.find(
                      (c) => !isMetadataOnlyChapterUrl(c.url) && chapterAccessOf(c) === "free"
                    ) ?? manga.chapters.find((c) => !isMetadataOnlyChapterUrl(c.url));
                  if (!firstReadable) {
                    toasts.push(t.tachibkCatalogChapterNoFilesToast, "info", 3200);
                    return;
                  }
                  openChapter(firstReadable);
                }}
                class="btn-3d btn-3d-surface min-h-[44px] flex-1 rounded-xl px-4 py-2.5 text-sm font-medium sm:min-h-[42px] sm:flex-initial"
              >
                {t.readFromFirst}
              </button>
            {/if}
          </div>
        </div>
      </div>
    </section>

    <!-- Chapter list controls + Quick Chapter Jump -->
    <section class="flex flex-col gap-3">
      <div class="flex flex-col gap-2.5 sm:flex-row sm:flex-wrap sm:items-center sm:justify-between sm:gap-3">
        <h2 class="text-base font-bold tracking-tight">{t.chaptersHeading}</h2>

        <div class="flex flex-wrap items-center gap-2">
          <!-- Quick Chapter Jump -->
          <form
            onsubmit={(e) => {
              e.preventDefault();
              handleQuickJump();
            }}
            class="flex min-h-[40px] flex-1 items-center gap-1.5 rounded-xl border px-2.5 py-1 text-xs sm:flex-initial"
            style="background-color: var(--surface); border-color: var(--border);"
          >
            <input
              type="text"
              bind:value={jumpInput}
              placeholder={t.quickJumpPlaceholder}
              class="min-w-0 flex-1 bg-transparent py-0.5 text-xs outline-none sm:w-28 sm:flex-initial"
            />
            <button
              type="submit"
              use:pressable
              class="btn-3d btn-3d-accent inline-flex min-h-[30px] items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-semibold"
              title={t.quickChapterJump}
            >
              <CornerDownLeft size={12} />
              <span>{t.quickJumpGo}</span>
            </button>
          </form>

          <!-- Filter chapters -->
          <div
            class="flex min-h-[40px] flex-1 items-center gap-2 rounded-xl border px-3 py-1.5 text-sm sm:flex-initial"
            style="background-color: var(--surface); border-color: var(--border);"
          >
            <Search size={14} class="shrink-0" style="color: var(--text-muted);" />
            <input
              type="text"
              bind:value={query}
              placeholder={t.filterChapters}
              class="min-w-0 flex-1 bg-transparent text-xs outline-none sm:w-36 sm:flex-initial"
            />
          </div>

          <button
            type="button"
            use:pressable
            onclick={() => {
              newestFirst = !newestFirst;
            }}
            class="btn-3d btn-3d-surface inline-flex min-h-[40px] items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium"
          >
            <ArrowDownUp size={14} class="chevron-rot" data-open={newestFirst ? "false" : "true"} />
            <span>{newestFirst ? t.newestFirst : t.oldestFirst}</span>
          </button>
        </div>
      </div>

      {#if chapterLanguages().length > 1}
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="text-xs font-medium" style="color: var(--text-muted);">
            {t.mangaLangFilterLabel}:
          </span>
          <button
            type="button"
            use:pressable
            onclick={() => {
              selectedChapterLang = "all";
            }}
            class="pill-3d rounded-lg border px-2.5 py-1 text-xs font-medium"
            style="border-color: {activeChapterLang() === 'all'
              ? 'var(--accent)'
              : 'var(--border)'}; background-color: {activeChapterLang() === 'all'
              ? 'var(--accent-soft)'
              : 'var(--surface)'}; color: {activeChapterLang() === 'all'
              ? 'var(--accent)'
              : 'var(--text)'};"
          >
            {t.mangaLangAll} ({manga.chapters.length})
          </button>
          {#each chapterLanguages() as lang (lang)}
            {@const count = manga.chapters.filter((c) => (c.language ?? "").toLowerCase() === lang).length}
            <button
              type="button"
              use:pressable
              onclick={() => {
                selectedChapterLang = lang;
              }}
              class="pill-3d rounded-lg border px-2.5 py-1 text-xs font-medium uppercase"
              style="border-color: {activeChapterLang() === lang
                ? 'var(--accent)'
                : 'var(--border)'}; background-color: {activeChapterLang() === lang
                ? 'var(--accent-soft)'
                : 'var(--surface)'}; color: {activeChapterLang() === lang
                ? 'var(--accent)'
                : 'var(--text)'};"
            >
              {lang} ({count})
            </button>
          {/each}
        </div>
      {/if}

      {#if accessCounts().hasNonFree || selectedAccessFilter !== "all"}
        {@const counts = accessCounts()}
        <div
          class="flex flex-wrap items-center gap-1.5"
          role="group"
          aria-label={t.chapterAccessFilterLabel}
        >
          <span class="text-xs font-medium" style="color: var(--text-muted);">
            {t.chapterAccessFilterLabel}:
          </span>
          <button
            type="button"
            use:pressable
            aria-pressed={selectedAccessFilter === "all"}
            onclick={() => {
              selectedAccessFilter = "all";
            }}
            class="pill-3d rounded-lg border px-2.5 py-1 text-xs font-medium"
            style="border-color: {selectedAccessFilter === 'all'
              ? 'var(--accent)'
              : 'var(--border)'}; background-color: {selectedAccessFilter === 'all'
              ? 'var(--accent-soft)'
              : 'var(--surface)'}; color: {selectedAccessFilter === 'all'
              ? 'var(--accent)'
              : 'var(--text)'};"
          >
            {t.chapterAccessAll} ({counts.all})
          </button>
          <button
            type="button"
            use:pressable
            aria-pressed={selectedAccessFilter === "free"}
            onclick={() => {
              selectedAccessFilter = "free";
            }}
            class="pill-3d rounded-lg border px-2.5 py-1 text-xs font-medium"
            style="border-color: {selectedAccessFilter === 'free'
              ? 'rgba(16, 185, 129, 0.5)'
              : 'var(--border)'}; background-color: {selectedAccessFilter === 'free'
              ? 'rgba(16, 185, 129, 0.14)'
              : 'var(--surface)'}; color: {selectedAccessFilter === 'free'
              ? '#10b981'
              : 'var(--text)'};"
          >
            {t.chapterAccessFree} ({counts.free})
          </button>
          <button
            type="button"
            use:pressable
            aria-pressed={selectedAccessFilter === "wait_free"}
            onclick={() => {
              selectedAccessFilter = "wait_free";
            }}
            class="pill-3d rounded-lg border px-2.5 py-1 text-xs font-medium"
            style="border-color: {selectedAccessFilter === 'wait_free'
              ? 'rgba(245, 158, 11, 0.5)'
              : 'var(--border)'}; background-color: {selectedAccessFilter === 'wait_free'
              ? 'rgba(245, 158, 11, 0.14)'
              : 'var(--surface)'}; color: {selectedAccessFilter === 'wait_free'
              ? '#d97706'
              : 'var(--text)'};"
          >
            {t.chapterAccessWaitFree} ({counts.wait_free})
          </button>
          <button
            type="button"
            use:pressable
            aria-pressed={selectedAccessFilter === "locked"}
            onclick={() => {
              selectedAccessFilter = "locked";
            }}
            class="pill-3d rounded-lg border px-2.5 py-1 text-xs font-medium"
            style="border-color: {selectedAccessFilter === 'locked'
              ? 'rgba(239, 68, 68, 0.45)'
              : 'var(--border)'}; background-color: {selectedAccessFilter === 'locked'
              ? 'rgba(239, 68, 68, 0.13)'
              : 'var(--surface)'}; color: {selectedAccessFilter === 'locked'
              ? 'var(--danger)'
              : 'var(--text)'};"
          >
            {t.chapterAccessLocked} ({counts.locked})
          </button>
        </div>
      {/if}

      <div
        class="max-h-[55dvh] overflow-y-auto overscroll-contain rounded-2xl border p-3"
        style="background-color: var(--surface); border-color: var(--border);"
      >
        {#if chaptersHydrating && manga.chapters.length === 0}
          <div class="grid grid-cols-1 gap-1.5 sm:grid-cols-2 lg:grid-cols-3">
            {#each Array(6) as _, i (i)}
              <div
                class="h-[42px] animate-pulse rounded-xl"
                style="background-color: var(--surface-subtle);"
              ></div>
            {/each}
          </div>
        {:else if filteredChapters().length === 0 && manga.chapters.length > 0}
          <div class="flex flex-col items-center justify-center gap-2 py-8 text-center">
            <p class="text-xs font-medium" style="color: var(--text-muted);">
              {t.chapterAccessFilterEmpty}
            </p>
            {#if selectedAccessFilter !== "all" || query.trim().length > 0}
              <button
                type="button"
                use:pressable
                onclick={() => {
                  selectedAccessFilter = "all";
                  query = "";
                }}
                class="btn-3d btn-3d-surface rounded-xl px-3 py-1.5 text-xs font-semibold"
              >
                {t.chapterAccessResetFilter}
              </button>
            {/if}
          </div>
        {:else}
        {#key `${newestFirst}:${activeChapterLang()}:${selectedAccessFilter}`}
          <div
            in:viewReveal|local={{ duration: 130, y: 3 }}
            class="grid grid-cols-1 gap-1.5 sm:grid-cols-2 lg:grid-cols-3"
          >
            {#each filteredChapters() as chapter (chapter.url)}
              {@const isCurrent =
                manga.progress !== null &&
                normUrl(manga.progress.chapterUrl) === normUrl(chapter.url)}
              {@const accessState = chapterAccessOf(chapter)}
              {@const isLocked = accessState === "locked"}
              {@const isWaitFree = accessState === "wait_free"}
              <button
                type="button"
                onclick={() => openChapter(chapter)}
                class="gpu-press flex min-h-[42px] items-center justify-between gap-2 rounded-xl border px-3 py-2 text-left text-sm hover:opacity-95"
                style="background-color: {isCurrent
                  ? 'var(--accent-soft)'
                  : 'var(--surface-subtle)'}; border-color: {isCurrent
                  ? 'color-mix(in srgb, var(--accent) 40%, transparent)'
                  : isLocked
                    ? 'rgba(239, 68, 68, 0.25)'
                    : isWaitFree
                      ? 'rgba(245, 158, 11, 0.3)'
                      : 'transparent'}; color: {isCurrent
                  ? 'var(--accent)'
                  : chapter.read || isLocked
                    ? 'var(--text-muted)'
                    : 'var(--text)'}; opacity: {chapter.read && !isCurrent
                  ? 0.56
                  : isLocked && !isCurrent
                    ? 0.86
                    : 1};"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    {#if chapter.volume}
                      <span
                        class="shrink-0 rounded px-1 py-0.5 text-[10px] font-semibold"
                        style="background-color: var(--surface-hover); color: var(--text-muted);"
                      >
                        V.{chapter.volume}
                      </span>
                    {/if}
                    <span class="truncate font-medium">{chapter.name}</span>
                  </div>
                  {#if chapter.publishedAt || chapter.scanlationGroup || (chapter.language && chapterLanguages().length > 1)}
                    <div class="mt-0.5 flex items-center gap-1.5 text-[10px]" style="color: var(--text-muted);">
                      {#if chapter.language && chapterLanguages().length > 1}
                        <span class="uppercase font-semibold">[{chapter.language}]</span>
                      {/if}
                      {#if chapter.publishedAt}
                        <span class="shrink-0">{chapter.publishedAt}</span>
                      {/if}
                      {#if chapter.scanlationGroup}
                        <span class="truncate">· {chapter.scanlationGroup}</span>
                      {/if}
                    </div>
                  {/if}
                </div>
                <div class="flex shrink-0 items-center gap-1.5">
                  <ChapterAccessBadge
                    {accessState}
                    waitFreeAt={chapter.waitFreeAt}
                    showFree={selectedAccessFilter === "free"}
                    compact
                  />
                  {#if chapter.sourceId === "tachibk:bookmarked"}
                    <Bookmark size={12} fill="currentColor" style="color: var(--accent);" />
                  {/if}
                  {#if chapter.read}
                    <Check size={14} class="opacity-75" />
                  {/if}
                </div>
              </button>
            {/each}
          </div>
        {/key}
        {/if}
      </div>
    </section>
    </div>
  {/if}
</div>

<!-- Locked Chapter State Modal (Bottom Sheet on Compact Mobile, Centered Dialog on sm+) -->
{#if lockedModalChapter && manga}
  {@const neighbors = findFreeNeighbors(lockedModalChapter)}
  <div
    class="fixed inset-0 z-50 flex items-end justify-center p-0 sm:items-center sm:p-4"
    style="padding-top: max(1rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    role="dialog"
    aria-modal="true"
    aria-label={t.chapterLockLockedTitle}
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local
      onclick={closeLockModal}
      class="modal-backdrop fixed inset-0"
    ></div>
    <div
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      class="modal-cq relative z-10 flex max-h-[calc(100dvh-1.5rem-var(--safe-top))] w-full max-w-lg flex-col overflow-y-auto overscroll-contain rounded-t-3xl p-4 sm:max-h-[calc(100dvh-2rem-var(--safe-top)-var(--safe-bottom))] sm:rounded-2xl sm:p-0"
      style="padding-bottom: max(1rem, var(--safe-bottom));"
    >
      <div class="relative">
        <button
          type="button"
          use:pressable
          onclick={closeLockModal}
          aria-label={t.cancel}
          class="absolute top-3 right-3 z-20 inline-flex h-8 w-8 items-center justify-center rounded-lg border"
          style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text-muted);"
        >
          <X size={15} />
        </button>
        <ChapterLockState
          accessState={chapterAccessOf(lockedModalChapter)}
          chapterName={lockedModalChapter.name}
          chapterUrl={lockedModalChapter.url}
          waitFreeAt={lockedModalChapter.waitFreeAt}
          prevFreeUrl={neighbors.prevFree?.url ?? null}
          prevFreeLabel={neighbors.prevFree?.name ?? null}
          nextFreeUrl={neighbors.nextFree?.url ?? null}
          nextFreeLabel={neighbors.nextFree?.name ?? null}
          onNavigateChapter={navigateToChapterUrl}
          onOpenExternal={(u) => void handleOpenExternal(u)}
          onBack={closeLockModal}
        />
      </div>
    </div>
  </div>
{/if}

<!-- Permanent Delete Confirmation Modal (Bottom Sheet on Compact Mobile, Centered Dialog on sm+) -->
{#if showDeleteModal && manga}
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
      onclick={closeDeleteModal}
      class="modal-backdrop fixed inset-0"
    ></div>
    <div
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      class="modal-cq relative z-10 flex max-h-[calc(100dvh-1.5rem-var(--safe-top))] w-full max-w-md flex-col gap-4 overflow-y-auto overscroll-contain rounded-t-3xl border-t p-5 shadow-2xl sm:max-h-[calc(100dvh-2rem-var(--safe-top)-var(--safe-bottom))] sm:rounded-2xl sm:border"
      style="background-color: var(--surface); border-color: var(--border); box-shadow: var(--shadow-lg); padding-bottom: max(1.25rem, var(--safe-bottom));"
    >
      <div class="sheet-handle -mt-2 sm:hidden" aria-hidden="true"></div>
      <div class="flex items-start gap-3">
        <div
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl"
          style="background-color: rgba(239, 68, 68, 0.14); color: var(--danger);"
        >
          <AlertTriangle size={20} />
        </div>
        <div class="min-w-0">
          <h3 class="text-base font-bold">{t.deleteMangaConfirmTitle}</h3>
          <p class="mt-1 text-xs leading-relaxed" style="color: var(--text-muted);">
            {t.deleteMangaConfirmScope(manga.title)}
          </p>
        </div>
      </div>

      <div class="modal-footer-stack flex items-center justify-end gap-2 pt-1">
        <button
          type="button"
          use:pressable
          disabled={deleting}
          onclick={closeDeleteModal}
          class="btn-3d btn-3d-subtle min-h-[40px] rounded-xl px-4 py-2 text-xs font-medium"
        >
          {t.cancel}
        </button>
        <button
          type="button"
          use:pressable
          disabled={deleting}
          onclick={confirmDeleteManga}
          class="btn-3d btn-3d-danger inline-flex min-h-[40px] items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold disabled:opacity-50"
        >
          {#if deleting}
            <LatticeLoader size="xs" tone="inherit" inline />
          {:else}
            <Trash2 size={13} />
          {/if}
          <span>{t.deleteMangaConfirmBtn}</span>
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- Full-Resolution Original Cover Lightbox (loads ?full=1 on demand without replacing disk thumbnail) -->
{#if coverLightboxOpen && manga?.coverToken}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 sm:p-8"
    style="padding-top: max(1rem, var(--safe-top)); padding-bottom: max(1rem, var(--safe-bottom)); padding-left: max(1rem, var(--safe-left)); padding-right: max(1rem, var(--safe-right));"
    role="dialog"
    aria-modal="true"
    aria-label={t.viewOriginalCover}
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local
      onclick={closeCoverLightbox}
      class="fixed inset-0 bg-black/88 backdrop-blur-sm"
    ></div>

    <button
      type="button"
      use:pressable
      onclick={closeCoverLightbox}
      aria-label={t.cancel}
      class="fixed top-4 right-4 z-20 inline-flex h-10 w-10 items-center justify-center rounded-full border border-white/15 bg-black/65 text-white backdrop-blur-md transition-colors hover:bg-black/85"
      style="top: max(1rem, var(--safe-top)); right: max(1rem, var(--safe-right));"
    >
      <X size={18} />
    </button>

    <div
      transition:viewReveal|local={{ duration: 160, y: 6 }}
      class="relative z-10 flex max-h-[88dvh] max-w-[92vw] items-center justify-center"
    >
      <img
        src={imgProxyUrl(manga.coverToken)}
        alt={manga.title}
        class="max-h-[88dvh] max-w-[92vw] rounded-2xl object-contain shadow-2xl transition-opacity duration-200 {coverFullLoaded && !coverFullFailed
          ? 'opacity-0'
          : 'opacity-100'}"
      />
      {#if !coverFullFailed}
        <img
          src={imgProxyUrl(manga.coverToken, false, { full: true })}
          alt={manga.title}
          onload={() => {
            coverFullLoaded = true;
          }}
          onerror={() => {
            coverFullFailed = true;
          }}
          class="absolute inset-0 m-auto max-h-[88dvh] max-w-[92vw] rounded-2xl object-contain shadow-2xl transition-opacity duration-200 {coverFullLoaded
            ? 'opacity-100'
            : 'opacity-0'}"
        />
      {/if}
      {#if !coverFullLoaded && !coverFullFailed}
        <div
          class="pointer-events-none absolute bottom-3 left-1/2 -translate-x-1/2 inline-flex items-center gap-2 rounded-full border border-white/15 bg-black/70 px-3 py-1.5 text-xs font-medium text-white backdrop-blur-md"
        >
          <LatticeLoader size="xs" tone="inherit" inline />
          <span>{t.loadingOriginalCover}</span>
        </div>
      {/if}
    </div>
  </div>
{/if}

<!-- Synchronized Underlying View Dim Scrim (driven by Flex Share spring progress 0 -> 0.48) -->
{#if flexShareMounted}
  <div
    bind:this={detailsScrimEl}
    aria-hidden="true"
    data-flex-details-scrim
    class="pointer-events-none fixed inset-0 z-40 bg-black"
    style="opacity: 0;"
  ></div>
{/if}

<!-- Manga Flex Share Card Composer Modal (iOS-style spring FLIP morph + mid-flight interruption) -->
{#if flexShareMounted && manga}
  <FlexShareModal
    open={flexShareOpen}
    title={manga.title}
    coverToken={manga.coverToken}
    tags={combinedTags().map((item) => item.label)}
    totalChapters={manga.chapters.length}
    chaptersRead={chaptersReadCount}
    scanlationGroup={resolvedScanlationGroup}
    status={manga.status}
    ageRating={manga.ageRating}
    anchorRect={flexShareAnchorRect}
    anchorRadius={flexShareAnchorRadius}
    onMorphProgress={handleFlexMorphProgress}
    onClose={closeFlexShare}
    onClosed={finishCloseFlexShare}
  />
{/if}
