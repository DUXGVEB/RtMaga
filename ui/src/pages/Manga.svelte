<script lang="ts">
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
    RefreshCw,
    Share2,
    Trash2,
  } from "lucide-svelte";
  import { untrack } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../lib/api";
  import { isMetadataOnlyChapterUrl, isTachibkCatalogSite } from "../lib/comicFormats";
  import CbzDropZone from "../lib/components/CbzDropZone.svelte";
  import ChapterLockState from "../lib/components/ChapterLockState.svelte";
  import CoverZoomModal from "../lib/components/CoverZoomModal.svelte";
  import GlassDialog from "../lib/components/GlassDialog.svelte";
  import GlassSheet from "../lib/components/GlassSheet.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import ReaderErrorCard from "../lib/components/ReaderErrorCard.svelte";
  import { pressable } from "../lib/motion";
  import { coverCache } from "../lib/stores/coverCache.svelte";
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
  let coverError = $state(false);
  let coverLoaded = $state(false);
  let zoomOpen = $state(false);
  let hidingManga = $state(false);
  let showDeleteModal = $state(false);
  let deletingManga = $state(false);
  let lockedChapterModal = $state<ChapterRefView | null>(null);
  let loadSeq = 0;

  const t = $derived(settingsStore.t);
  const preview = $derived(
    libraryCache.getMangaPreview(effectiveId) ?? libraryCache.getMangaPreview(id) ?? null
  );
  const displayCoverToken = $derived(manga?.coverToken ?? preview?.coverToken ?? null);
  const displayTitle = $derived(manga?.title ?? preview?.title ?? "");
  const displaySubtitleLabel = $derived(
    manga?.authors?.[0] || manga?.site || preview?.site || ""
  );
  const displaySite = $derived(manga?.site ?? preview?.site ?? "");
  const isLocalComic = $derived(displaySite === "local:cbz");
  const isCatalogOnly = $derived(isTachibkCatalogSite(displaySite));
  const heroTargetHidden = $derived(
    heroTransitionStore.isTargetHidden(id) || heroTransitionStore.isTargetHidden(effectiveId)
  );

  $effect(() => {
    const targetId = id;
    const resolved = libraryCache.getResolvedPendingId(targetId) ?? targetId;
    effectiveId = resolved;
    const cached = libraryCache.getMangaDetail(resolved);
    manga = cached ?? null;
    loading = !cached;
    chaptersHydrating = false;
    errorState = null;
    descExpanded = false;
    lockedChapterModal = null;
    showDeleteModal = false;
    void hydrate(targetId, resolved);
  });

  $effect(() => {
    const tok = displayCoverToken;
    coverError = false;
    coverLoaded = Boolean(tok && coverCache.isDecoded(effectiveId, tok));
  });

  async function hydrate(requestedId: number, resolvedId: number) {
    const seq = ++loadSeq;
    try {
      const pending = resolvedId < 0 ? libraryCache.getPendingManga(requestedId) : null;
      if (pending) {
        chaptersHydrating = true;
        loading = false;
        const resolved = await api.resolveUrl(pending.url);
        if (seq !== loadSeq) return;
        if (resolved.manga) {
          libraryCache.bindPendingResolvedId(requestedId, resolved.manga.id);
          effectiveId = resolved.manga.id;
          manga = resolved.manga;
          libraryCache.setMangaDetail(resolved.manga);
        }
        chaptersHydrating = false;
        return;
      }

      const detail = await api.getManga(resolvedId);
      if (seq !== loadSeq) return;
      manga = detail;
      libraryCache.setMangaDetail(detail);
      loading = false;

      if (libraryCache.consumeNeedsBackgroundRefresh(resolvedId)) {
        void refresh(true);
      }
    } catch (err) {
      if (seq !== loadSeq) return;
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
      const updated = await api.refreshManga(manga.id);
      manga = updated;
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
    const action = manga.hidden ? "unhide" : "hide";
    try {
      await api.setMangaHidden(manga.id, action);
      if (action === "hide") {
        libraryCache.removeMangaEverywhere(manga.id);
        void notificationsStore.refresh();
        router.goBack();
      } else {
        manga = { ...manga, hidden: false };
        libraryCache.setMangaDetail(manga);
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
      await api.deleteMangaPermanently(targetId);
      libraryCache.removeMangaEverywhere(targetId);
      void notificationsStore.refresh();
      updatesStore.setNewCountFromHistory(libraryCache.history.filter((it) => it.hasNew).length);
      showDeleteModal = false;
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

  async function shareManga() {
    if (!manga) return;
    const shareText = manga.url || manga.title;
    try {
      if (typeof navigator !== "undefined" && typeof navigator.share === "function") {
        await navigator.share({ title: manga.title, url: manga.url });
        return;
      }
      await navigator.clipboard.writeText(shareText);
      toasts.push(t.syncCopied, "info", 1800);
    } catch {
    }
  }

  function isChapterLocked(ch: ChapterRefView): boolean {
    return ch.accessState === "locked" || ch.accessState === "wait_free";
  }

  function startPrimary() {
    if (!manga) return;
    if (isCatalogOnly) {
      toasts.push(t.tachibkMetadataNote, "info", 2800);
      return;
    }
    const targetUrl = manga.progress?.chapterUrl || manga.chapters[0]?.url;
    if (!targetUrl || isMetadataOnlyChapterUrl(targetUrl)) {
      toasts.push(t.tachibkMetadataNote, "info", 2800);
      return;
    }
    router.goReader(
      manga.id,
      targetUrl,
      manga.progress?.scrollRatio ?? 0,
      manga.progress?.pageIndex ?? 0
    );
  }

  function openChapter(ch: ChapterRefView) {
    if (!manga) return;
    if (isCatalogOnly || isMetadataOnlyChapterUrl(ch.url)) {
      toasts.push(t.tachibkMetadataNote, "info", 2600);
      return;
    }
    if (isChapterLocked(ch)) {
      lockedChapterModal = ch;
      return;
    }
    router.goReader(manga.id, ch.url);
  }

  const orderedChapters = $derived(manga?.chapters ?? []);

  function findAdjacentFree(target: ChapterRefView, dir: -1 | 1): ChapterRefView | null {
    const list = orderedChapters;
    const idx = list.findIndex((c: ChapterRefView) => c.url === target.url);
    if (idx < 0) return null;
    for (let i = idx + dir; i >= 0 && i < list.length; i += dir) {
      if (!isChapterLocked(list[i])) return list[i];
    }
    return null;
  }

  const primaryCtaLabel = $derived(
    manga?.progress ? t.continueReading : t.startReading
  );
</script>

<div
  class="flex flex-col gap-5 pt-1"
  style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
>
  {#if errorState && !manga}
    <div class="flex min-h-[60dvh] items-center justify-center">
      <ReaderErrorCard error={errorState} />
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
            <img
              src={imgProxyUrl(displayCoverToken)}
              alt={displayTitle}
              onload={() => {
                if (displayCoverToken) coverCache.markDecoded(effectiveId, displayCoverToken);
                coverLoaded = true;
              }}
              onerror={() => {
                coverError = true;
              }}
              class="h-full w-full object-cover transition-opacity duration-200 {coverLoaded ? 'opacity-100' : 'opacity-0'}"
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
            aria-label={t.syncCopyCode}
            class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-lg"
            style="color: var(--text-muted);"
          >
            <Copy size={15} strokeWidth={1.9} />
          </button>
        </div>
      {/if}

      <div class="mt-3.5 flex items-center gap-1">
        <button
          type="button"
          use:pressable
          onclick={() => {
            showDeleteModal = true;
          }}
          aria-label={t.deleteMangaBtn}
          class="press-spring flex h-10 w-9 shrink-0 items-center justify-center rounded-full"
          style="color: var(--text-muted);"
        >
          <Trash2 size={18} strokeWidth={1.85} />
        </button>

        <button
          type="button"
          use:pressable
          onclick={() => void refresh(false)}
          disabled={refreshing || isLocalComic || isCatalogOnly}
          aria-label={t.refreshChapters}
          class="press-spring flex h-10 w-9 shrink-0 items-center justify-center rounded-full disabled:opacity-40"
          style="color: var(--text-muted);"
        >
          <RefreshCw size={18} strokeWidth={1.85} class={refreshing ? "animate-spin" : ""} />
        </button>

        <button
          type="button"
          use:pressable
          onclick={() => void hideManga()}
          disabled={hidingManga}
          aria-label={manga?.hidden ? t.unhideMangaBtn : t.hideMangaBtn}
          class="press-spring flex h-10 w-9 shrink-0 items-center justify-center rounded-full disabled:opacity-40"
          style="color: var(--text-muted);"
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
          onclick={() => void toggleBookmark()}
          aria-label={t.navBookmarks}
          class="press-spring flex h-10 w-9 shrink-0 items-center justify-center rounded-full"
          style="color: {manga?.bookmarked ? 'var(--text)' : 'var(--text-muted)'};"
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
          onclick={() => void shareManga()}
          aria-label="Share"
          class="press-spring flex h-10 w-9 shrink-0 items-center justify-center rounded-full"
          style="color: var(--text-muted);"
        >
          <Share2 size={18} strokeWidth={1.85} />
        </button>

        <button
          type="button"
          use:pressable
          onclick={startPrimary}
          disabled={!manga || orderedChapters.length === 0}
          class="btn-primary press-spring ml-1 h-11 min-w-0 flex-1 rounded-[12px] px-4 text-[14px] disabled:opacity-45"
        >
          <Play size={14} fill="currentColor" strokeWidth={0} />
          <span class="truncate">{primaryCtaLabel}</span>
        </button>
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

      {#if chaptersHydrating}
        <div class="card-surface flex min-h-[160px] items-center justify-center p-6">
          <LatticeLoader size="md" />
        </div>
      {:else}
        <div class="card-surface list-contain list-fade-mask overflow-hidden pb-6">
          {#each orderedChapters as ch, idx (ch.url)}
            {#if idx > 0}
              <div class="mx-4 h-px" style="background-color: var(--divider);"></div>
            {/if}
            <button
              type="button"
              use:pressable
              onclick={() => openChapter(ch)}
              class="press-spring flex min-h-[52px] w-full items-center justify-between gap-3 px-4 py-3 text-left"
            >
              <span
                class="flex min-w-0 flex-1 items-center gap-2 text-[14px] font-semibold"
                style="color: {ch.read ? 'var(--text-muted)' : 'var(--text)'};"
              >
                <span class="truncate">{ch.name}</span>
                {#if isChapterLocked(ch)}
                  <Lock size={13} class="shrink-0" style="color: var(--red-text);" />
                {/if}
              </span>
              <ChevronRight size={15} strokeWidth={2} class="shrink-0" style="color: var(--text-subtle);" />
            </button>
          {/each}
        </div>
      {/if}
    </section>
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

<GlassSheet
  open={Boolean(lockedChapterModal)}
  onClose={() => {
    lockedChapterModal = null;
  }}
>
  {#if lockedChapterModal && manga}
    {@const prevFree = findAdjacentFree(lockedChapterModal, -1)}
    {@const nextFree = findAdjacentFree(lockedChapterModal, 1)}
    <div class="p-4">
      <ChapterLockState
        accessState={lockedChapterModal.accessState}
        chapterName={lockedChapterModal.name}
        chapterUrl={lockedChapterModal.url}
        waitFreeAt={lockedChapterModal.waitFreeAt}
        lockReason={null}
        prevFreeUrl={prevFree?.url ?? null}
        nextFreeUrl={nextFree?.url ?? null}
        prevFreeLabel={prevFree?.name ?? null}
        nextFreeLabel={nextFree?.name ?? null}
        onNavigateChapter={(url) => {
          lockedChapterModal = null;
          router.goReader(manga!.id, url);
        }}
        onOpenExternal={(url) => void api.openExternalUrl(url)}
        onBack={() => {
          lockedChapterModal = null;
        }}
      />
    </div>
  {/if}
</GlassSheet>
