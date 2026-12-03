<script lang="ts">
  import { untrack } from "svelte";
  import { BookOpen, CheckCircle2, Clock, Sparkles, Trash2, ZoomIn } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { api, imgProxyUrl } from "../lib/api";
  import CoverZoomModal from "../lib/components/CoverZoomModal.svelte";
  import { coverCache } from "../lib/stores/coverCache.svelte";
  import { isMetadataOnlyChapterUrl, isTachibkCatalogSite } from "../lib/comicFormats";
  import {
    flipDuration,
    itemExit,
    popoverPop,
    pressable,
    shouldStaggerItem,
    staggerDelay,
    viewReveal,
  } from "../lib/motion";
  import { heroTransitionStore } from "../lib/stores/heroTransition.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import { updatesStore } from "../lib/stores/updates.svelte";
  import type { HistoryItemView } from "../lib/types";

  let loading = $state(!libraryCache.historyLoaded);
  let confirmingClear = $state(false);
  let failedCovers = $state<Record<number, boolean>>({});
  let zoomTarget = $state<{ coverToken: string; title: string } | null>(null);
  let loadSeq = 0;

  const items = $derived(libraryCache.history);
  const t = $derived(settingsStore.t);

  async function load(showSkeleton: boolean) {
    const seq = ++loadSeq;
    if (showSkeleton) loading = true;
    try {
      const loaded = await api.listHistory();
      if (seq !== loadSeq) return;
      libraryCache.setHistory(loaded);
      updatesStore.setNewCountFromHistory(loaded.filter((i) => i.hasNew).length);
    } catch {
      if (seq !== loadSeq) return;
      if (!libraryCache.historyLoaded) {
        libraryCache.setHistory([]);
      }
    } finally {
      if (seq === loadSeq) {
        loading = false;
      }
    }
  }

  $effect(() => {
    void updatesStore.lastFound;
    const showSkeleton = untrack(() => !libraryCache.historyLoaded);
    void load(showSkeleton);
  });

  function goMangaWithHero(item: HistoryItemView, triggerEl?: HTMLElement | null) {
    libraryCache.setMangaPreview({
      id: item.mangaId,
      title: item.title,
      coverToken: item.coverToken,
      site: item.site,
      isCompleted: item.isCompleted,
      unreadCount: item.unreadCount,
      bookmarked: item.bookmarked,
    });
    const coverEl =
      triggerEl?.closest("[data-hero-card]")?.querySelector<HTMLElement>("[data-hero-cover-src]") ??
      null;
    heroTransitionStore.captureFromElement(coverEl, item.coverToken, item.mangaId);
    router.goManga(item.mangaId);
  }

  function resumeFromCover(item: HistoryItemView, triggerEl?: HTMLElement | null) {
    if (isTachibkCatalogSite(item.site) || isMetadataOnlyChapterUrl(item.chapterUrl)) {
      goMangaWithHero(item, triggerEl);
      return;
    }
    if (item.isCompleted && !item.hasNew) {
      toasts.push(t.toastMangaCompletedNoResume, "info", 2800);
      return;
    }
    router.goReader(item.mangaId, item.chapterUrl, item.scrollRatio, item.pageIndex);
  }

  async function removeOne(mangaId: number, e: MouseEvent) {
    e.stopPropagation();
    try {
      await api.removeHistory(mangaId);
      libraryCache.removeHistoryItem(mangaId);
      updatesStore.setNewCountFromHistory(libraryCache.history.filter((i) => i.hasNew).length);
      toasts.push(t.toastRemovedHistory, "info");
    } catch {
      toasts.push(t.toastHistoryUpdateFailed, "error");
    }
  }

  async function clearAll() {
    try {
      await api.clearHistory();
      libraryCache.clearHistory();
      confirmingClear = false;
      updatesStore.setNewCountFromHistory(0);
      toasts.push(t.toastClearedHistory, "info");
    } catch {
      toasts.push(t.toastHistoryUpdateFailed, "error");
    }
  }

  function formatTime(unixSecs: number): string {
    const date = new Date(unixSecs * 1000);
    return date.toLocaleString(settingsStore.locale, {
      hour: "2-digit",
      minute: "2-digit",
      month: "short",
      day: "2-digit",
    });
  }

  type GroupKey = "today" | "yesterday" | "earlier";

  function groupKey(unixSecs: number): GroupKey {
    const now = new Date();
    const d = new Date(unixSecs * 1000);
    const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const startYesterday = startToday - 86_400_000;
    const ts = d.getTime();
    if (ts >= startToday) return "today";
    if (ts >= startYesterday) return "yesterday";
    return "earlier";
  }

  const grouped = $derived(() => {
    const order: GroupKey[] = ["today", "yesterday", "earlier"];
    const labels: Record<GroupKey, string> = {
      today: t.today,
      yesterday: t.yesterday,
      earlier: t.earlier,
    };
    const map = new Map<GroupKey, HistoryItemView[]>();
    for (const k of order) map.set(k, []);
    for (const item of items) {
      map.get(groupKey(item.readAt))?.push(item);
    }
    return order
      .map((key) => ({ key, label: labels[key], list: map.get(key) ?? [] }))
      .filter((g) => g.list.length > 0);
  });
</script>

<div class="mx-auto flex w-full max-w-4xl flex-col gap-6 px-4 py-6 sm:px-8 sm:py-8">
  <div class="flex flex-wrap items-center justify-between gap-4">
    <div class="flex items-center gap-2.5">
      <h1 class="text-2xl font-bold tracking-tight">{t.historyTitle}</h1>
      {#if items.length > 0}
        <span
          class="rounded-full px-2.5 py-0.5 text-xs font-semibold tabular-nums"
          style="background-color: var(--surface-hover); color: var(--text-muted);"
        >
          {items.length}
        </span>
      {/if}
    </div>

    {#if items.length > 0}
      {#if confirmingClear}
        <div in:popoverPop|local={{ duration: 150, y: 0 }} class="flex items-center gap-2">
          <button
            type="button"
            use:pressable
            onclick={clearAll}
            class="btn-3d btn-3d-danger min-h-[38px] rounded-xl px-3.5 py-1.5 text-xs font-semibold"
          >
            {t.confirmClear}
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => {
              confirmingClear = false;
            }}
            class="btn-3d btn-3d-surface min-h-[38px] rounded-xl px-3.5 py-1.5 text-xs font-medium"
          >
            {t.cancel}
          </button>
        </div>
      {:else}
        <span in:popoverPop|local={{ duration: 140, y: 0 }} class="inline-flex">
          <button
            type="button"
            use:pressable
            onclick={() => {
              confirmingClear = true;
            }}
            class="btn-3d btn-3d-surface inline-flex min-h-[38px] items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs font-medium"
            style="color: var(--danger);"
          >
            <Trash2 size={14} />
            <span>{t.clearAll}</span>
          </button>
        </span>
      {/if}
    {/if}
  </div>

  {#if loading}
    <div class="flex flex-col gap-3">
      {#each Array(4) as _, i (i)}
        <div
          class="h-20 animate-pulse rounded-2xl"
          style="background-color: var(--surface-hover);"
        ></div>
      {/each}
    </div>
  {:else if items.length === 0}
    <div
      in:viewReveal|local={{ duration: 165, y: 6 }}
      class="flex flex-col items-center justify-center gap-3 rounded-2xl border border-dashed py-16 text-center"
      style="border-color: var(--border-strong); color: var(--text-muted);"
    >
      <Clock size={30} strokeWidth={1.5} />
      <div class="text-sm font-medium" style="color: var(--text);">{t.historyEmptyTitle}</div>
    </div>
  {:else}
    {#each grouped() as group (group.key)}
      <section out:itemExit|local class="flex flex-col gap-2.5">
        <h2 class="text-xs font-semibold tracking-wider uppercase" style="color: var(--text-muted);">
          {group.label}
        </h2>
        <div class="list-contain flex flex-col gap-2">
          {#each group.list as item, idx (item.mangaId)}
            {@const completedOnly = item.isCompleted && !item.hasNew}
            {@const animateStagger = shouldStaggerItem(idx, group.list.length)}
            <div
              animate:flip={{ duration: flipDuration(175, group.list.length) }}
              out:itemExit|local
              data-hero-card
              class="card-contain surface-card flex items-center gap-3.5 rounded-2xl p-3 sm:gap-4"
              class:stagger-item={animateStagger}
              style={animateStagger ? `--stagger-delay: ${staggerDelay(idx, 18, 180, group.list.length)}ms;` : undefined}
            >
              <div class="relative h-16 w-12 shrink-0">
                <button
                  type="button"
                  use:pressable
                  data-hero-cover-src
                  onclick={(e) => resumeFromCover(item, e.currentTarget)}
                  title={completedOnly ? t.toastMangaCompletedNoResume : t.coverTapResumeHint}
                  class="gpu-press h-full w-full cursor-pointer overflow-hidden rounded-xl hover:scale-[1.03]"
                  style="background-color: var(--surface-subtle);"
                >
                {#if item.coverToken && !failedCovers[item.mangaId]}
                  {@const decoded = coverCache.isDecoded(item.mangaId, item.coverToken)}
                  <img
                    src={imgProxyUrl(item.coverToken)}
                    alt=""
                    loading={decoded ? "eager" : "lazy"}
                    decoding={decoded ? "sync" : "async"}
                    onload={() => {
                      if (item.coverToken) coverCache.markDecoded(item.mangaId, item.coverToken);
                    }}
                    onerror={() => {
                      failedCovers = { ...failedCovers, [item.mangaId]: true };
                    }}
                    class="h-full w-full object-cover"
                  />
                {:else}
                  <div class="flex h-full w-full items-center justify-center" style="color: var(--text-muted);">
                    <BookOpen size={18} />
                  </div>
                {/if}
                </button>
                {#if item.coverToken && !failedCovers[item.mangaId]}
                  <button
                    type="button"
                    onclick={(e) => {
                      e.stopPropagation();
                      if (item.coverToken) zoomTarget = { coverToken: item.coverToken, title: item.title };
                    }}
                    title={t.viewOriginalCover}
                    aria-label={t.viewOriginalCover}
                    class="absolute right-0.5 bottom-0.5 inline-flex h-5 w-5 items-center justify-center rounded-md text-white opacity-80 backdrop-blur-sm transition-opacity hover:opacity-100"
                    style="background-color: rgba(11, 11, 15, 0.72);"
                  >
                    <ZoomIn size={11} />
                  </button>
                {/if}
              </div>

              <div class="min-w-0 flex-1 overflow-hidden">
                <div class="flex min-w-0 flex-wrap items-center gap-1.5">
                  <button
                    type="button"
                    onclick={(e) => goMangaWithHero(item, e.currentTarget)}
                    class="max-w-full truncate text-left text-sm font-semibold hover:underline"
                  >
                    {item.title}
                  </button>
                  {#if item.hasNew}
                    <span
                      class="inline-flex min-w-0 max-w-full items-center gap-1 overflow-hidden rounded-full px-2 py-0.5 text-[10px] font-semibold"
                      style="background-color: var(--accent); color: var(--accent-fg);"
                    >
                      <Sparkles size={10} class="shrink-0" />
                      <span class="truncate">{item.latestChapterName ?? t.badgeNew}</span>
                    </span>
                  {:else if completedOnly}
                    <span
                      class="inline-flex min-w-0 max-w-full items-center gap-1 overflow-hidden rounded-full px-2 py-0.5 text-[10px] font-semibold"
                      style="background-color: rgba(16, 185, 129, 0.14); color: #10b981;"
                    >
                      <CheckCircle2 size={10} class="shrink-0" />
                      <span class="truncate">{t.badgeCompleted}</span>
                    </span>
                  {/if}
                  {#if isTachibkCatalogSite(item.site)}
                    <span
                      class="inline-flex min-w-0 max-w-full items-center overflow-hidden rounded-full px-2 py-0.5 text-[10px] font-semibold"
                      style="background-color: var(--accent-soft); color: var(--accent);"
                    >
                      <span class="truncate">{t.tachibkCatalogShortBadge}</span>
                    </span>
                  {/if}
                  {#if item.unreadCount > 0}
                    <span
                      class="inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[10px] font-semibold"
                      style="background-color: var(--surface-hover); color: var(--text-muted);"
                    >
                      {t.unreadBadge(item.unreadCount)}
                    </span>
                  {/if}
                </div>
                <div class="mt-0.5 flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs" style="color: var(--text-muted);">
                  <span class="min-w-0 truncate">{item.chapterName}</span>
                  <span class="shrink-0 whitespace-nowrap opacity-80">{formatTime(item.readAt)}</span>
                </div>
              </div>

              <div class="flex shrink-0 items-center gap-1.5">
                <button
                  type="button"
                  use:pressable
                  onclick={(e) => goMangaWithHero(item, e.currentTarget)}
                  class="btn-3d btn-3d-subtle min-h-[38px] rounded-xl px-3 py-1.5 text-xs font-medium"
                >
                  {t.chaptersBtn}
                </button>
                <button
                  type="button"
                  use:pressable
                  onclick={(e) => removeOne(item.mangaId, e)}
                  class="btn-3d btn-3d-subtle flex min-h-[38px] min-w-[38px] items-center justify-center rounded-xl opacity-85 hover:opacity-100"
                  style="color: var(--danger);"
                  title={t.removeHistoryTooltip}
                  aria-label={t.removeHistoryTooltip}
                >
                  <Trash2 size={15} />
                </button>
              </div>
            </div>
          {/each}
        </div>
      </section>
    {/each}
  {/if}
</div>

<CoverZoomModal
  open={Boolean(zoomTarget)}
  coverToken={zoomTarget?.coverToken}
  title={zoomTarget?.title ?? ""}
  onClose={() => (zoomTarget = null)}
/>
