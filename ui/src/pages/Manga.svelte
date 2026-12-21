<script lang="ts">
  import { downloadsStore } from "../lib/stores/downloads.svelte";
  import {
    Book,
    Bookmark,
    BookOpen,
    ChevronRight,
    Copy,
    Eye,
    EyeOff,
    Link2,
    Lock,
    Play,
    QrCode,
    RefreshCw,
    Share2,
    Trash2,
  } from "lucide-svelte";
  import { untrack } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../lib/api";
  import { getQrSvg } from "../lib/qr";
  import { isMetadataOnlyChapterUrl, isTachibkCatalogSite } from "../lib/comicFormats";
  import { FETCH_FAILURE_STRINGS } from "../lib/fetchFailureStrings";
  import { formatSiteLabel } from "../lib/siteLabel";
  import CbzDropZone from "../lib/components/CbzDropZone.svelte";

  import CoverZoomModal from "../lib/components/CoverZoomModal.svelte";
  import FlexCardEditorModal from "../lib/flexcard/FlexCardEditorModal.svelte";
  import type { FlexCardData } from "../lib/flexcard/types";
  import GlassDialog from "../lib/components/GlassDialog.svelte";
  import GlassSheet from "../lib/components/GlassSheet.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import ReaderErrorCard from "../lib/components/ReaderErrorCard.svelte";
  import { pressable } from "../lib/motion";
  import { coverCache } from "../lib/stores/coverCache.svelte";
  import { fetchFailureStore } from "../lib/stores/fetchFailure.svelte";
  import { heroTransitionStore } from "../lib/stores/heroTransition.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { notificationsStore } from "../lib/stores/notifications.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import { updatesStore } from "../lib/stores/updates.svelte";
  import type { ChapterRefView, FormattedAppError, MangaView } from "../lib/types";

  let { id }: { id: number } = $props();

  let effectiveId = $state(untrack(() => libraryCache.getResolvedPendingId(id) ?? id));
  let manga = $state<MangaView | null>(
    untrack(() => libraryCache.getMangaDetail(libraryCache.getResolvedPendingId(id) ?? id) ?? null)
  );
  let loading = $state(
    untrack(() => !libraryCache.getMangaDetail(libraryCache.getResolvedPendingId(id) ?? id))
  );
  let chaptersHydrating = $state(false);
  let refreshing = $state(false);
  let errorState = $state<FormattedAppError | null>(null);
  let descExpanded = $state(false);
  let qrOpen = $state(false);
  let qrSvg = $state("");

  async function openQr() {
    if (!manga?.url) return;
    try {
      const svg = await getQrSvg(manga.url);
      if (!svg) return;
      qrSvg = svg;
      qrOpen = true;
    } catch (e) {
      toasts.push(formatAppError(e, settingsStore.value.language).detail, "error", 3600);
    }
  }
  const initialCoverToken = untrack(() => {
    const p = libraryCache.getMangaPreview(effectiveId) ?? libraryCache.getMangaPreview(id) ?? null;
    return manga?.coverToken ?? p?.coverToken ?? null;
  });
  let coverError = $state(false);
  let coverLoaded = $state(
    untrack(() => Boolean(initialCoverToken && coverCache.isDecoded(effectiveId, initialCoverToken)))
  );
  let coverSkipFade = $state(untrack(() => coverLoaded));
  let coverFallbackStage = $state<0 | 1 | 2>(0);
  let coverImgEl = $state<HTMLImageElement | null>(null);
  let lockedCoverToken = $state<{ id: number; token: string } | null>(
    untrack(() => (initialCoverToken ? { id: effectiveId, token: initialCoverToken } : null))
  );
  let zoomOpen = $state(false);
  let flexCardOpen = $state(false);
  let flexCardOrigin = $state<{ x: number; y: number; width: number; height: number } | null>(null);
  let hidingManga = $state(false);
  let showDeleteModal = $state(false);
  let deletingManga = $state(false);
  let lockedChapterModal = $state<ChapterRefView | null>(null);
  let isWebViewModeHost = $state(false);
  let loadSeq = 0;

  const t = $derived(settingsStore.t);
  const preview = $derived(
    libraryCache.getMangaPreview(effectiveId) ?? libraryCache.getMangaPreview(id) ?? null
  );
  const rawCoverToken = $derived(manga?.coverToken ?? preview?.coverToken ?? null);
  const displayCoverToken = $derived.by(() => {
    if (lockedCoverToken && lockedCoverToken.id === effectiveId && rawCoverToken) {
      return lockedCoverToken.token;
    }
    return rawCoverToken;
  });
  const coverSrc = $derived.by(() => {
    const tok = displayCoverToken;
    if (!tok) return "";
    if (coverFallbackStage === 1) return imgProxyUrl(tok, false, { full: true });
    if (coverFallbackStage === 2) return imgProxyUrl(tok, true, { full: true });
    return imgProxyUrl(tok);
  });
  const displayTitle = $derived(manga?.title ?? preview?.title ?? "");
  const displaySite = $derived(manga?.site ?? preview?.site ?? "");
  const displaySubtitleLabel = $derived(
    manga?.authors?.[0]?.trim() || formatSiteLabel(displaySite)
  );
  const isLocalComic = $derived(displaySite === "local:cbz");
  const isCatalogOnly = $derived(isTachibkCatalogSite(displaySite));
  const heroTargetHidden = $derived(
    heroTransitionStore.isTargetHidden(id) || heroTransitionStore.isTargetHidden(effectiveId)
  );

  $effect(() => {
    const targetId = id;
    untrack(() => {
      const resolved = libraryCache.getResolvedPendingId(targetId) ?? targetId;
      effectiveId = resolved;
      const cached = libraryCache.getMangaDetail(resolved);
      const nextPreview =
        libraryCache.getMangaPreview(resolved) ?? libraryCache.getMangaPreview(targetId) ?? null;
      const nextTok = cached?.coverToken ?? nextPreview?.coverToken ?? null;
      const sameLockedToken = Boolean(
        nextTok && lockedCoverToken && lockedCoverToken.token === nextTok
      );
      const nextReady = Boolean(
        nextTok && (coverCache.isDecoded(resolved, nextTok) || (sameLockedToken && coverLoaded))
      );
      manga = cached ?? null;
      loading = !cached;
      chaptersHydrating = false;
      errorState = null;
      descExpanded = false;
      lockedChapterModal = null;
      showDeleteModal = false;
      lockedCoverToken = nextTok ? { id: resolved, token: nextTok } : null;
      coverFallbackStage = 0;
      coverError = false;
      coverLoaded = nextReady;
      coverSkipFade = nextReady;
      void hydrate(targetId, resolved);
    });
  });

  $effect(() => {
    const tok = displayCoverToken;
    const targetId = effectiveId;
    if (!tok) {
      coverLoaded = false;
      coverSkipFade = false;
      coverError = false;
      return;
    }
    const alreadyReady =
      coverCache.isDecoded(targetId, tok) ||
      untrack(() => Boolean(coverImgEl && coverImgEl.complete && coverImgEl.naturalWidth > 0));
    if (alreadyReady) {
      coverLoaded = true;
      coverSkipFade = true;
      coverError = false;
      if (!lockedCoverToken || lockedCoverToken.id !== targetId) {
        lockedCoverToken = { id: targetId, token: tok };
      }
    } else if (!lockedCoverToken || lockedCoverToken.id !== targetId) {
      lockedCoverToken = { id: targetId, token: tok };
    }
  });

  function handleCoverLoad() {
    if (displayCoverToken) {
      coverCache.markDecoded(effectiveId, displayCoverToken);
      lockedCoverToken = { id: effectiveId, token: displayCoverToken };
    }
    coverError = false;
    coverLoaded = true;
  }

  function handleCoverError() {
    if (coverFallbackStage < 2) {
      coverFallbackStage = (coverFallbackStage + 1) as 1 | 2;
      return;
    }
    coverError = true;
  }

  async function refreshHostReadMode(url: string | undefined) {
    if (!url || !/^https?:\/\//i.test(url)) {
      isWebViewModeHost = false;
      return;
    }
    try {
      const mode = await api.getHostReadMode(url);
      isWebViewModeHost = mode === "webview";
    } catch {
      isWebViewModeHost = false;
    }
  }

  async function hydrate(requestedId: number, resolvedId: number, explicitRetry = false) {
    const seq = ++loadSeq;
    const pending = resolvedId < 0 ? libraryCache.getPendingManga(requestedId) : null;
    try {
      if (pending) {
        const openedWebView = await fetchFailureStore.maybeOpenInWebViewMode(pending.url, {
          onTryNormalMode: () => {
            void hydrate(requestedId, resolvedId, true);
          },
        });
        if (openedWebView || seq !== loadSeq) return;
        chaptersHydrating = true;
        loading = false;
        const resolved = await api.importMangaFromUrl(pending.url);
        if (seq !== loadSeq) return;
        libraryCache.bindPendingResolvedId(requestedId, resolved.manga.id);
        if (lockedCoverToken && coverLoaded) {
          lockedCoverToken = { id: resolved.manga.id, token: lockedCoverToken.token };
        }
        effectiveId = resolved.manga.id;
        manga = resolved.manga;
        libraryCache.setMangaDetail(resolved.manga);
        chaptersHydrating = false;
        void refreshHostReadMode(resolved.manga.url);
        return;
      }

      const detail = await api.getManga(resolvedId);
      if (seq !== loadSeq) return;
      manga = detail;
      libraryCache.setMangaDetail(detail);
      loading = false;
      void refreshHostReadMode(detail.url);

      if (libraryCache.consumeNeedsBackgroundRefresh(resolvedId)) {
        void refresh(true);
      }
    } catch (err) {
      if (seq !== loadSeq) return;
      if (pending) {
        fetchFailureStore.handleFetchError(
          err,
          pending.url,
          () => {
            void hydrate(requestedId, resolvedId, true);
          },
          { explicitRetry }
        );
      }
      if (!manga) {
        errorState = formatAppError(err, settingsStore.value.language);
      }
      loading = false;
      chaptersHydrating = false;
    }
  }

  async function refresh(silent = false) {
    if (!manga || refreshing || isLocalComic || isCatalogOnly) return;
    refreshing = true;
    try {
      const updated = await api.getManga(manga.id);
      manga = updated;
      if (updated.coverToken && updated.coverToken !== displayCoverToken) {
        const nextReady = coverCache.isDecoded(updated.id, updated.coverToken);
        lockedCoverToken = { id: updated.id, token: updated.coverToken };
        coverFallbackStage = 0;
        coverError = false;
        coverLoaded = nextReady;
        coverSkipFade = nextReady;
      }
      libraryCache.setMangaDetail(updated);
      if (!silent) {
        toasts.push(t.toastChaptersUpdated, "success", 2000);
      }
    } catch (err) {
      if (!silent) {
        toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3600);
      }
    } finally {
      refreshing = false;
    }
  }

  async function toggleBookmark() {
    if (!manga) return;
    try {
      const next = await api.toggleBookmark(manga.id);
      manga = { ...manga, bookmarked: next };
      libraryCache.setMangaDetail(manga);
      if (!next) {
        libraryCache.removeBookmarkItem(manga.id);
      } else {
        libraryCache.invalidateBookmarks();
      }
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3000);
    }
  }

  async function hideManga() {
    if (!manga || hidingManga) return;
    hidingManga = true;
    const targetId = manga.id;
    const targetTitle = manga.title;
    const action = manga.hidden ? "unhide" : "hide";
    try {
      await api.setMangaHidden(targetId, action);
      if (action === "hide") {
        libraryCache.removeMangaEverywhere(targetId);
        void notificationsStore.refresh();
        toasts.push(
          `${t.hideMangaBtn}: ${targetTitle}`,
          "info",
          4500,
          {
            label: t.unhideMangaBtn,
            onClick: () => {
              void api
                .setMangaHidden(targetId, "unhide")
                .then(() => {
                  libraryCache.invalidate();
                  void notificationsStore.refresh();
                  toasts.push(targetTitle, "success", 2200);
                })
                .catch(() => {});
            },
          }
        );
        router.goBack();
      } else {
        manga = { ...manga, hidden: false };
        libraryCache.setMangaDetail(manga);
        toasts.push(targetTitle, "success", 2200);
      }
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3000);
    } finally {
      hidingManga = false;
    }
  }

  async function confirmDeleteManga() {
    if (!manga || deletingManga) return;
    deletingManga = true;
    try {
      const targetId = manga.id;
      const targetTitle = manga.title;
      await api.deleteMangaPermanently(targetId);
      libraryCache.removeMangaEverywhere(targetId);
      coverCache.invalidate(targetId);
      void notificationsStore.refresh();
      updatesStore.setNewCountFromHistory(libraryCache.history.filter((it) => it.hasNew).length);
      showDeleteModal = false;
      toasts.push(`${t.deleteMangaBtn}: ${targetTitle}`, "info", 2600);
      router.goHome();
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3500);
    } finally {
      deletingManga = false;
    }
  }

  async function copyUrl() {
    if (!manga?.url) return;
    try {
      await navigator.clipboard.writeText(manga.url);
      toasts.push(t.syncCopied, "info", 1800);
    } catch {
    }
  }

  function openFlexCard(e: MouseEvent) {
    if (!manga) return;
    const rect = (e.currentTarget as HTMLElement | null)?.getBoundingClientRect();
    flexCardOrigin = rect
      ? { x: rect.left, y: rect.top, width: rect.width, height: rect.height }
      : null;
    flexCardOpen = true;
  }

  function splitDisplayTags(rawList: string[] | undefined): string[] {
    if (!rawList || rawList.length === 0) return [];
    const out: string[] = [];
    const seen = new Set<string>();
    for (const item of rawList) {
      for (const part of item.split(/[,;、，；|]/)) {
        const clean = part.trim();
        if (!clean) continue;
        const key = clean.toLowerCase();
        if (seen.has(key)) continue;
        seen.add(key);
        out.push(clean);
      }
    }
    return out;
  }

  const displayTags = $derived(splitDisplayTags(manga?.tags));
  const displayGenres = $derived(splitDisplayTags(manga?.genres));

  const flexCardInitialData = $derived.by<FlexCardData>(() => {
    const readCount = manga ? manga.chapters.filter((c) => c.read).length : 0;
    const totalCh = manga?.chapters.length ?? 0;
    const pct =
      totalCh > 0
        ? Math.round((readCount / totalCh) * 100)
        : Math.round((manga?.progress?.scrollRatio ?? 0) * 100);
    const bestScore = manga?.externalRatings?.find((r) => r.score !== null)?.score ?? null;
    const mergedTags = displayTags.length > 0 ? displayTags : displayGenres;
    return {
      title: manga?.title ?? displayTitle,
      author: manga?.authors[0] || (manga ? formatSiteLabel(manga.site) : ""),
      source: manga ? formatSiteLabel(manga.site) : "",
      status: manga?.status || (manga?.isCompleted ? "Hoàn thành" : "Đang tiến hành"),
      genre: displayGenres[0] || mergedTags[0] || "Manga",
      tags: mergedTags,
      description: manga?.description ?? "",
      chapters: totalCh,
      rating: bestScore !== null ? `★ ${bestScore.toFixed(1)}` : "★",
      views: readCount,
      url: manga?.url ?? "",
      progress: pct,
      cover: displayCoverToken ? imgProxyUrl(displayCoverToken, false, { full: true }) : undefined,
    };
  });

  function isChapterLocked(ch: ChapterRefView): boolean {
    return ch.accessState === "locked" || ch.accessState === "wait_free";
  }

  async function startPrimary() {
    if (!manga) return;
    if (isCatalogOnly) {
      toasts.push(t.tachibkMetadataNote, "info", 2800);
      return;
    }
    const targetUrl = manga.progress?.chapterUrl || manga.chapters[0]?.url || manga.url;
    if (!targetUrl || isMetadataOnlyChapterUrl(targetUrl)) {
      toasts.push(t.tachibkMetadataNote, "info", 2800);
      return;
    }
    const openedWebView = await fetchFailureStore.maybeOpenInWebViewMode(targetUrl, {
      mangaId: manga.id,
      onTryNormalMode: (finalUrl) => {
        isWebViewModeHost = false;
        if (manga) {
          router.goReader(manga.id, finalUrl, 0, 0);
        }
      },
    });
    if (openedWebView) return;
    router.goReader(
      manga.id,
      targetUrl,
      manga.progress?.scrollRatio ?? 0,
      manga.progress?.pageIndex ?? 0
    );
  }

  async function openChapter(ch: ChapterRefView) {
    if (!manga) return;
    if (isCatalogOnly || isMetadataOnlyChapterUrl(ch.url)) {
      toasts.push(t.tachibkMetadataNote, "info", 2600);
      return;
    }
    const openedWebView = await fetchFailureStore.maybeOpenInWebViewMode(ch.url, {
      mangaId: manga.id,
      onTryNormalMode: (finalUrl) => {
        isWebViewModeHost = false;
        if (manga) {
          router.goReader(manga.id, finalUrl, 0, 0);
        }
      },
    });
    if (openedWebView) return;
    router.goReader(manga.id, ch.url);
  }

  async function resetNormalMode() {
    if (!manga?.url) return;
    await fetchFailureStore.tryNormalModeForUrl(manga.url, () => {
      isWebViewModeHost = false;
    });
    isWebViewModeHost = false;
  }

  const orderedChapters = $derived(manga?.chapters ?? []);
  const dlProgress = $derived(manga ? downloadsStore.get(manga.id) : null);
  const effectiveDownloadStatus = $derived(
    dlProgress?.status ?? manga?.downloadStatus ?? "none"
  );
  const completedCount = $derived(
    dlProgress?.completedChapters ??
      orderedChapters.filter((c) => c.downloadStatus === "done").length
  );
  const totalCount = $derived(
    dlProgress?.totalChapters ?? orderedChapters.length
  );

  async function retryChapter(chUrl: string) {
    if (!manga) return;
    try {
      const updated = await api.retryChapterDownload(manga.id, chUrl);
      manga = updated;
      libraryCache.setMangaDetail(updated);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3200);
    }
  }

  const primaryCtaLabel = $derived(
    manga?.progress ? t.continueReading : t.startReading
  );
</script><div
  class="flex flex-col gap-5 pt-1"
  style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
>
  {#if errorState && !manga}
    <div class="flex min-h-[60dvh] items-center justify-center">
      <ReaderErrorCard
        error={errorState}
        onReload={() => {
          errorState = null;
          loading = true;
          void hydrate(id, effectiveId);
        }}
      />
    </div>
  {:else if loading && !preview}
    <div class="card-surface p-4">
      <div class="flex gap-4">
        <div class="h-[162px] w-[114px] shrink-0 animate-pulse rounded-[14px]" style="background-color: var(--surface-inset);"></div>
        <div class="flex flex-1 flex-col justify-center gap-2.5">
          <div class="h-3 w-20 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
          <div class="h-6 w-4/5 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
          <div class="h-1 w-7 rounded-full" style="background-color: var(--surface-inset);"></div>
          <div class="h-3.5 w-24 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
        </div>
      </div>
    </div>
  {:else}
    <section class="card-surface flex flex-col rounded-[24px] p-4">
      <div class="flex gap-4">
        <button
          type="button"
          use:pressable
          onclick={() => {
            if (displayCoverToken) zoomOpen = true;
          }}
          data-hero-cover-target="manga-{effectiveId}"
          aria-label={displayTitle}
          class="press-spring relative h-[162px] w-[114px] shrink-0 overflow-hidden rounded-[14px]"
          style="background-color: var(--surface-inset); opacity: {heroTargetHidden ? 0 : 1};"
        >
          {#if displayCoverToken && !coverError}
            {#if !coverLoaded}
              <div
                class="pointer-events-none absolute inset-0 flex items-center justify-center"
                style="color: var(--text-muted);"
                aria-hidden="true"
              >
                <BookOpen size={24} strokeWidth={1.5} class="opacity-35" />
              </div>
            {/if}
            <img
              bind:this={coverImgEl}
              src={coverSrc}
              alt={displayTitle}
              decoding={coverSkipFade ? "sync" : "async"}
              onload={handleCoverLoad}
              onerror={handleCoverError}
              class="h-full w-full object-cover {coverSkipFade ? '' : 'transition-opacity duration-200'} {coverLoaded ? 'opacity-100' : 'opacity-0'}"
            />
          {:else}
            <div class="flex h-full w-full items-center justify-center" style="color: var(--text-muted);">
              <BookOpen size={28} strokeWidth={1.5} class="opacity-45" />
            </div>
          {/if}
        </button>

        <div class="flex min-w-0 flex-1 flex-col justify-center">
          {#if displaySubtitleLabel}
            <div
              class="truncate text-[11px] font-semibold tracking-[0.06em] uppercase"
              style="color: var(--text-muted);"
            >
              {displaySubtitleLabel}
            </div>
          {/if}

          <h1
            class="mt-1 line-clamp-3 text-[22px] font-extrabold leading-[1.18] tracking-[-0.02em]"
            style="color: var(--text);"
          >
            {displayTitle}
          </h1>

          <div
            class="mt-2.5 h-[3px] w-7 rounded-full"
            style="background-color: var(--text);"
            aria-hidden="true"
          ></div>

          <div
            class="mt-2.5 flex items-center gap-1.5 text-[12.5px] font-medium"
            style="color: var(--text-muted);"
          >
            <Book size={14} strokeWidth={1.9} />
            <span>{t.chapterCount(orderedChapters.length)}</span>
          </div>
        </div>
      </div>

      {#if manga?.description}
        <button
          type="button"
          onclick={() => {
            descExpanded = !descExpanded;
          }}
          class="mt-4 text-left text-[13px] leading-relaxed {descExpanded ? '' : 'line-clamp-3'}"
          style="color: var(--text-muted);"
        >
          {manga.description}
        </button>
      {/if}

      {#if manga && manga.altTitles.length > 0}
        <div
          class="mt-2.5 line-clamp-2 text-[12px] leading-snug"
          style="color: var(--text-muted);"
        >
          {manga.altTitles.slice(0, 6).join(" · ")}
        </div>
      {/if}

      {#if displayTags.length > 0}
        <div class="mt-3 flex flex-wrap gap-1.5">
          {#each displayTags.slice(0, 15) as tag (tag)}
            <span
              class="inset-field rounded-full px-2.5 py-1 text-[11.5px] font-medium"
              style="color: var(--text-muted);"
            >
              {tag}
            </span>
          {/each}
        </div>
      {/if}

      {#if manga && manga.externalRatings.some((r) => r.score !== null || r.url)}
        <div class="mt-3 flex flex-wrap gap-1.5">
          {#each manga.externalRatings.filter((r) => r.score !== null || r.url) as r (r.source)}
            <button
              type="button"
              use:pressable
              disabled={!r.url}
              onclick={() => r.url && void api.openExternalUrl(r.url)}
              class="inset-field press-spring rounded-full px-2.5 py-1 text-[11.5px] font-semibold"
              style="color: var(--text);"
            >
              {r.source}
              {r.score !== null ? ` ★ ${r.score.toFixed(1)}` : ""}
            </button>
          {/each}
        </div>
      {/if}

      {#if manga?.url}
        <div class="inset-field mt-3.5 flex h-11 items-center gap-2.5 rounded-[12px] px-3">
          <Link2 size={15} strokeWidth={1.9} class="shrink-0" style="color: var(--text-muted);" />
          <button
            type="button"
            onclick={() => void api.openExternalUrl(manga!.url)}
            class="min-w-0 flex-1 truncate text-left text-[12.5px]"
            style="color: var(--text-muted);"
          >
            {manga.url}
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => void copyUrl()}
            aria-label={t.diagnosticsCopyPathBtn}
            class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-lg"
            style="color: var(--text-muted);"
          >
            <Copy size={15} strokeWidth={1.9} />
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => void openQr()}
            aria-label="QR"
            class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-lg"
            style="color: var(--text-muted);"
          >
            <QrCode size={15} strokeWidth={1.9} />
          </button>
        </div>
      {/if}

      <div class="mt-4 flex flex-col gap-2.5">
        <button
          type="button"
          use:pressable
          onclick={() => void startPrimary()}
          disabled={!manga || (orderedChapters.length === 0 && !isWebViewModeHost)}
          class="btn-primary press-spring h-11 w-full rounded-[14px] px-4 text-[14px] disabled:opacity-45"
        >
          <Play size={14} fill="currentColor" strokeWidth={0} />
          <span>{primaryCtaLabel}</span>
        </button>

        {#if isWebViewModeHost}
          <button
            type="button"
            use:pressable
            onclick={() => void resetNormalMode()}
            class="btn-secondary press-spring h-10 w-full rounded-[12px] px-4 text-[13px] font-semibold"
          >
            {FETCH_FAILURE_STRINGS.tryNormalModeBtn}
          </button>
        {/if}

        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-1">
            <button
              type="button"
              use:pressable
              onclick={() => void toggleBookmark()}
              aria-label={t.navBookmarks}
              aria-pressed={Boolean(manga?.bookmarked)}
              class="press-spring flex h-10 w-10 shrink-0 items-center justify-center rounded-full"
              style="background-color: var(--surface-inset); color: {manga?.bookmarked ? 'var(--text)' : 'var(--text-muted)'};"
            >
              <Bookmark
                size={18}
                strokeWidth={manga?.bookmarked ? 2.2 : 1.85}
                fill={manga?.bookmarked ? "currentColor" : "none"}
              />
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => void refresh(false)}
              disabled={refreshing || isLocalComic || isCatalogOnly}
              aria-label={t.refreshChapters}
              class="press-spring flex h-10 w-10 shrink-0 items-center justify-center rounded-full disabled:opacity-40"
              style="background-color: var(--surface-inset); color: var(--text-muted);"
            >
              <RefreshCw size={18} strokeWidth={1.85} class={refreshing ? "animate-spin" : ""} />
            </button>

            <button
              type="button"
              use:pressable
              onclick={openFlexCard}
              aria-label="FlexCard"
              class="press-spring flex h-10 w-10 shrink-0 items-center justify-center rounded-full"
              style="background-color: var(--surface-inset); color: var(--text-muted);"
            >
              <Share2 size={18} strokeWidth={1.85} />
            </button>
          </div>

          <div class="flex items-center gap-1.5">
            <button
              type="button"
              use:pressable
              onclick={() => void hideManga()}
              disabled={hidingManga}
              aria-label={manga?.hidden ? t.unhideMangaBtn : t.hideMangaBtn}
              class="press-spring flex h-10 w-10 shrink-0 items-center justify-center rounded-full disabled:opacity-40"
              style="background-color: var(--surface-inset); color: var(--text-muted);"
            >
              {#if manga?.hidden}
                <Eye size={18} strokeWidth={1.85} />
              {:else}
                <EyeOff size={18} strokeWidth={1.85} />
              {/if}
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => {
                showDeleteModal = true;
              }}
              aria-label={t.deleteMangaBtn}
              class="press-spring flex h-10 w-10 shrink-0 items-center justify-center rounded-full"
              style="background-color: var(--surface-inset); color: var(--red-text);"
            >
              <Trash2 size={17} strokeWidth={1.85} />
            </button>
          </div>
        </div>
      </div>

      {#if isLocalComic && manga}
        <div class="mt-3 border-t pt-3" style="border-color: var(--divider);">
          <CbzDropZone
            compact
            targetMangaId={manga.id}
            onImported={(updated) => {
              manga = updated;
              libraryCache.setMangaDetail(updated);
            }}
          />
        </div>
      {/if}
    </section>

    {#if !manga?.metadataMissing}
    <section class="flex flex-col gap-2.5">
      <div class="flex items-center justify-between gap-2 px-0.5">
        <h2 class="text-[16px] font-bold" style="color: var(--text);">
          {t.chaptersHeading}
        </h2>
        <span
          class="rounded-[8px] border px-2.5 py-0.5 text-[12px] font-semibold tabular-nums"
          style="border-color: var(--border-strong); color: var(--text-muted);"
        >
          {orderedChapters.length}
        </span>
      </div>

      {#if !isLocalComic && !isCatalogOnly && effectiveDownloadStatus === "downloading"}
        <div class="card-surface mb-3 flex flex-col gap-2 p-3.5">
          <div class="flex items-center justify-between gap-2 text-[13px] font-semibold">
            <span style="color: var(--text);">
              {t.downloadStatusDownloading}
              {#if dlProgress && dlProgress.imagesTotal > 0}
                <span class="ml-1.5 text-[12px] font-normal" style="color: var(--text-muted);">
                  ({t.downloadImagesProgress(dlProgress.imagesDone, dlProgress.imagesTotal)})
                </span>
              {/if}
            </span>
            <button
              type="button"
              use:pressable
              onclick={() => manga && void api.cancelMangaDownload(manga.id)}
              class="btn-secondary press-spring rounded-[10px] px-3 py-1 text-[12px]"
            >
              {t.downloadCancelBtn}
            </button>
          </div>
          {#if dlProgress && dlProgress.imagesTotal > 0}
            <div class="h-1.5 w-full overflow-hidden rounded-full" style="background-color: var(--divider);">
              <div
                class="h-full rounded-full transition-all duration-300"
                style="width: {Math.round((dlProgress.imagesDone / dlProgress.imagesTotal) * 100)}%; background-color: var(--accent);"
              ></div>
            </div>
          {/if}
        </div>
      {/if}

      {#if chaptersHydrating}
        <div class="card-surface flex min-h-[160px] items-center justify-center p-6">
          <LatticeLoader size="md" />
        </div>
      {:else}
        <div class="card-surface list-contain list-fade-mask overflow-hidden pb-14">
          {#each orderedChapters as ch, idx (ch.url)}
            {#if idx > 0}
              <div class="mx-4 h-px" style="background-color: var(--divider);"></div>
            {/if}
            <div class="flex min-h-[52px] w-full items-center justify-between gap-2 px-4 py-3">
              <button
                type="button"
                use:pressable
                onclick={() => void openChapter(ch)}
                class="press-spring flex min-w-0 flex-1 items-center gap-2 text-left text-[14px] font-semibold"
                style="color: {ch.read ? 'var(--text-muted)' : 'var(--text)'};"
              >
                <span class="truncate">{ch.name}</span>
                {#if !isLocalComic && ch.downloadStatus === "downloading"}
                  <span class="text-[11px]" style="color: var(--accent);">{t.downloadStatusDownloading}</span>
                {:else if !isLocalComic && ch.downloadStatus === "done"}
                  <span class="text-[11px]" style="color: var(--text-subtle);">{t.downloadStatusDone}</span>
                {/if}
              </button>
              {#if !isLocalComic && ch.downloadStatus === "failed"}
                <button
                  type="button"
                  onclick={() => void retryChapter(ch.url)}
                  class="shrink-0 rounded-[8px] px-2 py-0.5 text-[11px] font-semibold"
                  style="background-color: var(--red-bg, rgba(239,68,68,0.15)); color: var(--red-text);"
                >
                  {t.downloadRetryChapterBtn}
                </button>
              {/if}
              <ChevronRight size={15} strokeWidth={2} class="shrink-0" style="color: var(--text-subtle);" />
            </div>
          {/each}
        </div>
      {/if}
    </section>
    {/if}
  {/if}
</div>

<CoverZoomModal
  open={zoomOpen}
  coverToken={displayCoverToken}
  title={displayTitle}
  onClose={() => {
    zoomOpen = false;
  }}
/>

<FlexCardEditorModal
  open={flexCardOpen}
  initialData={flexCardInitialData}
  originRect={flexCardOrigin}
  onClose={() => {
    flexCardOpen = false;
  }}
  onOpenQr={() => {
    flexCardOpen = false;
    void openQr();
  }}
/>

<GlassDialog
  open={showDeleteModal}
  onClose={() => {
    if (!deletingManga) showDeleteModal = false;
  }}
>
  <h2 class="text-[17px] font-bold" style="color: var(--text);">
    {t.deleteMangaConfirmTitle}
  </h2>
  <p class="mt-2 text-[13px] leading-relaxed" style="color: var(--text-muted);">
    {displayTitle}
  </p>
  <div class="mt-5 flex items-center justify-end gap-2">
    <button
      type="button"
      use:pressable
      disabled={deletingManga}
      onclick={() => {
        showDeleteModal = false;
      }}
      class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {t.cancel}
    </button>
    <button
      type="button"
      use:pressable
      disabled={deletingManga}
      onclick={() => void confirmDeleteManga()}
      class="btn-destructive-text press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {#if deletingManga}
        <LatticeLoader size="xs" tone="inherit" />
      {:else}
        <span>{t.deleteMangaBtn}</span>
      {/if}
    </button>
  </div>
</GlassDialog>

<GlassDialog
  open={qrOpen}
  onClose={() => {
    qrOpen = false;
  }}
>
  <div
    class="mx-auto aspect-square w-full max-w-[280px] rounded-[12px] bg-white p-3 text-[#111114] [&_svg]:block [&_svg]:h-full [&_svg]:w-full"
    role="img"
    aria-label="QR"
  >
    {@html qrSvg}
  </div>
  <p class="mt-3 break-all text-center text-[12px]" style="color: var(--text-muted);">
    {manga?.url ?? ""}
  </p>
</GlassDialog>

<GlassSheet
  open={Boolean(lockedChapterModal)}
  onClose={() => {
    lockedChapterModal = null;
  }}
>
  {#if lockedChapterModal && manga}
      <div class="p-4"></div>
  {/if}
</GlassSheet>
