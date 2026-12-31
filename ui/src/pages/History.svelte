<script lang="ts">
  import { BookOpen, Trash2, X } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, imgProxyUrl } from "../lib/api";
  import { resolveCoverResumeTarget } from "../lib/mangaCardActions";
  import EmptyStateCard from "../lib/components/EmptyStateCard.svelte";
  import GlassDialog from "../lib/components/GlassDialog.svelte";
  import LatticeLoader from "../lib/components/LatticeLoader.svelte";
  import { pressable } from "../lib/motion";
  import { coverCache } from "../lib/stores/coverCache.svelte";
  import { fetchFailureStore } from "../lib/stores/fetchFailure.svelte";
  import { heroTransitionStore } from "../lib/stores/heroTransition.svelte";
  import { libraryCache } from "../lib/stores/libraryCache.svelte";
  import { router } from "../lib/stores/router.svelte";
  import { settingsStore } from "../lib/stores/settings.svelte";
  import { toasts } from "../lib/stores/toast.svelte";
  import { updatesStore } from "../lib/stores/updates.svelte";
  import type { HistoryItemView } from "../lib/types";

  let loading = $state(!libraryCache.historyLoaded);
  let failedCovers = $state<Record<string, boolean>>({});
  let showClearAllModal = $state(false);
  let clearingAll = $state(false);
  const t = $derived(settingsStore.t);
  const items = $derived(libraryCache.history);

  async function load(showSpinner = false) {
    if (showSpinner && !libraryCache.historyLoaded) {
      loading = true;
    }
    try {
      const list = await api.listHistory();
      libraryCache.setHistory(list);
      updatesStore.setNewCountFromHistory(list.filter((it) => it.hasNew).length);
    } catch {
    } finally {
      loading = false;
    }
  }

  let lastRefreshSeq = -1;

  onMount(() => {
    lastRefreshSeq = router.transitionSeq;
    void load(!libraryCache.historyLoaded);
  });

  $effect(() => {
    const seq = router.transitionSeq;
    const isHistory = router.current.name === "history";
    const loaded = libraryCache.historyLoaded;
    if (!isHistory) return;
    if (seq !== lastRefreshSeq || !loaded) {
      lastRefreshSeq = seq;
      void load(!loaded);
    }
  });

  $effect(() => {
    void updatesStore.lastFound;
    if (updatesStore.lastFound.length > 0) {
      void load(false);
    }
  });

  function formatGroupLabel(unixSecs: number): string {
    const d = new Date(unixSecs * 1000);
    const now = new Date();
    const isToday =
      d.getFullYear() === now.getFullYear() &&
      d.getMonth() === now.getMonth() &&
      d.getDate() === now.getDate();
    if (isToday) return "Today";
    return `${d.getDate()}/${d.getMonth() + 1}/${d.getFullYear()}`;
  }

  function formatTime(unixSecs: number): string {
    return new Date(unixSecs * 1000).toLocaleTimeString(settingsStore.locale, {
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  const grouped = $derived.by(() => {
    const map = new Map<string, HistoryItemView[]>();
    const sorted = [...items].sort((a, b) => b.readAt - a.readAt);
    for (const item of sorted) {
      const label = formatGroupLabel(item.readAt);
      const bucket = map.get(label);
      if (bucket) {
        bucket.push(item);
      } else {
        map.set(label, [item]);
      }
    }
    return Array.from(map.entries()).map(([label, entries]) => ({ label, entries }));
  });

  function openMangaDetail(item: HistoryItemView, coverEl?: HTMLElement | null) {
    libraryCache.setMangaPreview({
      id: item.mangaId,
      title: item.title,
      coverToken: item.coverToken,
      coverPending: libraryCache.isCoverLoaderActive(
        item.mangaId,
        item.coverPending,
        item.coverToken
      ),
      site: item.site,
      isCompleted: item.isCompleted,
      unreadCount: item.unreadCount,
      bookmarked: item.bookmarked,
    });
    if (coverEl && item.coverToken) {
      heroTransitionStore.captureFromElement(coverEl, item.coverToken, item.mangaId);
    }
    router.goManga(item.mangaId);
  }

  async function openEntry(item: HistoryItemView) {
    const target = resolveCoverResumeTarget(item);
    const resumeUrl = target.kind === "reader" ? target.chapterUrl : item.mangaUrl;
    const openedWebView = await fetchFailureStore.maybeOpenInWebViewMode(resumeUrl, {
      mangaId: item.mangaId,
      onTryNormalMode: (finalUrl) => {
        router.goReader(item.mangaId, finalUrl, 0, 0);
      },
    });
    if (openedWebView) return;
    libraryCache.setMangaPreview({
      id: item.mangaId,
      title: item.title,
      coverToken: item.coverToken,
      coverPending: libraryCache.isCoverLoaderActive(
        item.mangaId,
        item.coverPending,
        item.coverToken
      ),
      site: item.site,
      isCompleted: item.isCompleted,
      unreadCount: item.unreadCount,
      bookmarked: item.bookmarked,
    });
    if (target.kind === "detail") {
      router.goManga(item.mangaId);
      return;
    }
    router.goReader(target.mangaId, target.chapterUrl, target.scrollRatio, target.pageIndex);
  }

  async function removeOne(item: HistoryItemView) {
    try {
      await api.removeHistory(item.mangaId);
      libraryCache.removeHistoryItem(item.mangaId);
      toasts.push(t.toastRemovedHistory, "info", 1800);
    } catch {
    }
  }

  async function confirmClearAll() {
    if (clearingAll) return;
    clearingAll = true;
    try {
      await api.clearHistory();
      libraryCache.clearHistory();
      updatesStore.setNewCountFromHistory(0);
      showClearAllModal = false;
      toasts.push(t.toastClearedHistory, "success", 2000);
    } catch {
      toasts.push(t.toastHistoryUpdateFailed, "error", 2400);
    } finally {
      clearingAll = false;
    }
  }
</script><div
  class="flex flex-col gap-4 pt-1"
  style="padding-left: max(16px, var(--safe-left)); padding-right: max(16px, var(--safe-right));"
>
  <div class="flex items-center justify-between gap-2">
    <h1 class="page-title">{t.navHistory}</h1>
    {#if !loading && items.length > 0}
      <button
        type="button"
        use:pressable
        onclick={() => {
          showClearAllModal = true;
        }}
        class="btn-destructive-text press-spring inline-flex h-8 shrink-0 items-center gap-1.5 rounded-[10px] px-2.5 text-[12px]"
      >
        <Trash2 size={13} />
        <span>{t.clearAll}</span>
      </button>
    {/if}
  </div>

  {#if loading}
    <div class="flex flex-col gap-4">
      <div class="card-surface overflow-hidden">
        {#each Array.from({ length: 3 }) as _, i (i)}
          <div class="flex items-center gap-3 px-4 py-3" style={i > 0 ? "border-top: 1px solid var(--divider);" : ""}>
            <div class="aspect-[4/5] w-[52px] shrink-0 animate-pulse rounded-[12px]" style="background-color: var(--surface-inset);"></div>
            <div class="min-w-0 flex-1">
              <div class="h-4 w-3/5 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
              <div class="mt-2 h-3 w-2/5 animate-pulse rounded" style="background-color: var(--surface-inset);"></div>
            </div>
          </div>
        {/each}
      </div>
    </div>
  {:else if grouped.length === 0}
    <EmptyStateCard message="Let's read something!" />
  {:else}
    <div class="list-contain list-fade-mask flex flex-col gap-4 pb-10">
      {#each grouped as group (group.label)}
        <section class="flex flex-col gap-2">
          <h2 class="canvas-meta-label px-0.5 text-[13px] font-semibold" style="color: var(--text-muted);">
            {group.label}
          </h2>
          <div class="card-surface overflow-hidden">
            {#each group.entries as item, idx (item.mangaId)}
              {@const itemCoverPending = libraryCache.isCoverLoaderActive(
                item.mangaId,
                item.coverPending,
                item.coverToken
              )}
              {#if idx > 0}
                <div class="mx-4 h-px" style="background-color: var(--divider);"></div>
              {/if}
              <div class="flex min-h-[76px] items-center gap-3 px-3.5 py-2.5">
                <button
                  type="button"
                  use:pressable
                  onclick={() => void openEntry(item)}
                  aria-label={item.title}
                  class="press-spring relative aspect-[4/5] w-[52px] shrink-0 overflow-hidden rounded-[12px] border"
                  style={itemCoverPending
                    ? "border-color: var(--border); background-color: #000000; color: #ffffff;"
                    : "border-color: var(--border); background-color: var(--surface-inset);"}
                >
                  {#if itemCoverPending}
                    <div class="flex h-full w-full items-center justify-center">
                      <LatticeLoader size="sm" tone="inherit" />
                    </div>
                  {:else if item.coverToken && !failedCovers[item.coverToken]}
                    <img
                      src={imgProxyUrl(item.coverToken)}
                      alt={item.title}
                      loading={idx < 6 ? "eager" : "lazy"}
                      decoding="async"
                      onload={() => {
                        if (item.coverToken) {
                          coverCache.markDecoded(item.mangaId, item.coverToken);
                        }
                      }}
                      onerror={() => {
                        if (item.coverToken) {
                          failedCovers[item.coverToken] = true;
                        }
                      }}
                      class="h-full w-full object-cover"
                    />
                  {:else}
                    <div class="flex h-full w-full items-center justify-center" style="color: var(--text-subtle);">
                      <BookOpen size={18} strokeWidth={1.6} />
                    </div>
                  {/if}
                </button>
                <button
                  type="button"
                  use:pressable
                  onclick={(e) =>
                    openMangaDetail(
                      item,
                      e.currentTarget.previousElementSibling as HTMLElement | null
                    )}
                  class="press-spring min-w-0 flex-1 text-left"
                >
                  <div class="truncate text-[14px] font-bold" style="color: var(--text);">
                    {item.title}
                  </div>
                  <div class="mt-0.5 flex items-center gap-2 text-[12px]" style="color: var(--text-muted);">
                    <span class="truncate">{item.chapterName}</span>
                    <span class="shrink-0 tabular-nums" style="color: var(--text-subtle);">
                      {formatTime(item.readAt)}
                    </span>
                  </div>
                </button>
                <button
                  type="button"
                  use:pressable
                  onclick={() => void removeOne(item)}
                  aria-label={t.removeHistoryTooltip}
                  class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-full"
                  style="color: var(--text-muted);"
                >
                  <X size={15} />
                </button>
              </div>
            {/each}
          </div>
        </section>
      {/each}
    </div>
  {/if}
</div>

<GlassDialog
  open={showClearAllModal}
  onClose={() => {
    if (!clearingAll) showClearAllModal = false;
  }}
>
  <h2 class="text-[16px] font-bold" style="color: var(--text);">{t.clearAll}</h2>
  <p class="mt-2 text-[13px] leading-relaxed" style="color: var(--text-muted);">
    {t.historySubtitle}
  </p>
  <div class="mt-5 flex justify-end gap-2">
    <button
      type="button"
      use:pressable
      disabled={clearingAll}
      onclick={() => {
        showClearAllModal = false;
      }}
      class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {t.cancel}
    </button>
    <button
      type="button"
      use:pressable
      disabled={clearingAll}
      onclick={() => void confirmClearAll()}
      class="btn-destructive-text press-spring h-10 rounded-[12px] px-4 text-[13px] disabled:opacity-45"
    >
      {t.confirmClear}
    </button>
  </div>
</GlassDialog>
