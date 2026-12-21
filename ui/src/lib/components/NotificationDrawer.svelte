<script lang="ts">
  import { Bell, BookOpen, CheckCheck, ExternalLink, RotateCw, Trash2, X } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { api, imgProxyUrl } from "../api";
  import { createOverlayGuard, flipDuration, itemExit, pressable } from "../motion";
  import { extractionJobsStore } from "../stores/extractionJobs.svelte";
  import { notificationsStore } from "../stores/notifications.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { NotificationItemView } from "../types";
  import GlassSheet from "./GlassSheet.svelte";

  const t = $derived(settingsStore.t);
  const drawerGuard = createOverlayGuard(180);
  let failedCovers = $state<Record<number, boolean>>({});
  let unavailablePrompt = $state<NotificationItemView | null>(null);

  function closeDrawerSafely() {
    if (!drawerGuard.canAct()) return;
    drawerGuard.lock();
    unavailablePrompt = null;
    notificationsStore.closeDrawer();
  }

  function formatTime(unixSecs: number): string {
    return new Date(unixSecs * 1000).toLocaleString(settingsStore.locale, {
      month: "short",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function statusBadgeLabel(item: NotificationItemView): string | null {
    if (item.kind !== "chapter_extraction") return null;
    if (item.status === "failed") return "Failed";
    if (item.status === "interrupted") return "Interrupted";
    return "Ready";
  }

  async function openItem(item: NotificationItemView) {
    void notificationsStore.markRead(item.id);
    if (item.kind === "chapter_extraction") {
      if (item.status === "failed" || item.status === "interrupted") {
        void retryItem(item);
        return;
      }
      try {
        const check = await api.checkChapterReadyForRead(item.mangaId, item.latestChapterUrl);
        if (!check.available) {
          unavailablePrompt = item;
          return;
        }
        notificationsStore.closeDrawer();
        router.goReader(item.mangaId, check.chapterUrl, check.scrollRatio, check.pageIndex);
      } catch {
        unavailablePrompt = item;
      }
      return;
    }
    notificationsStore.closeDrawer();
    router.goManga(item.mangaId);
  }

  async function retryItem(item: NotificationItemView) {
    unavailablePrompt = null;
    void notificationsStore.markRead(item.id);
    notificationsStore.closeDrawer();
    await extractionJobsStore.startExplicit(item.mangaId, item.latestChapterUrl);
  }

  async function openInWebView(item: NotificationItemView) {
    void notificationsStore.markRead(item.id);
    notificationsStore.closeDrawer();
    try {
      await api.openWebViewReader(item.latestChapterUrl, item.mangaId, {
        close: "Close",
        bookmark: "Bookmark",
        bookmarked: "Bookmarked",
        tryNormal: "WebView, no offline",
      });
    } catch (err) {
      toasts.push(String(err), "error", 3200);
    }
  }
</script><GlassSheet open={notificationsStore.drawerOpen} onClose={closeDrawerSafely} maxHeight="84dvh">
  <div
    class="flex items-center justify-between gap-2 border-b px-4 pt-1 pb-3"
    style="border-color: var(--divider);"
  >
    <div class="flex items-center gap-2.5">
      <span class="icon-tile">
        <Bell size={16} strokeWidth={2} />
      </span>
      <h2 class="text-[16px] font-bold" style="color: var(--text);">
        {t.notifCenterTitle}
      </h2>
      {#if notificationsStore.unreadCount > 0}
        <span
          class="rounded-full px-2 py-0.5 text-[11px] font-bold tabular-nums"
          style="background-color: var(--primary-fill); color: var(--primary-fg);"
        >
          {notificationsStore.unreadCount}
        </span>
      {/if}
    </div>

    <div class="flex items-center gap-1">
      {#if notificationsStore.unreadCount > 0}
        <button
          type="button"
          use:pressable
          onclick={() => notificationsStore.markAllRead()}
          aria-label={t.notifMarkAllRead}
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style="background-color: var(--chip-bg); color: var(--text);"
        >
          <CheckCheck size={16} />
        </button>
      {/if}

      {#if notificationsStore.items.length > 0}
        <button
          type="button"
          use:pressable
          onclick={() => notificationsStore.clearAll()}
          aria-label={t.clearAll}
          class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
          style="background-color: var(--chip-bg); color: var(--red-text);"
        >
          <Trash2 size={15} />
        </button>
      {/if}

      <button
        type="button"
        use:pressable
        onclick={closeDrawerSafely}
        aria-label={t.cancel}
        class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
        style="background-color: var(--chip-bg); color: var(--text);"
      >
        <X size={16} />
      </button>
    </div>
  </div>

  {#if unavailablePrompt}
    <div
      class="mx-4 mt-3 rounded-[14px] p-3.5"
      style="background-color: var(--surface-inset); border: 1px solid var(--divider);"
    >
      <div class="text-[13px] font-bold" style="color: var(--text);">
        {unavailablePrompt.chapterName || unavailablePrompt.chapterRange} is no longer available.
      </div>
      <div class="mt-2.5 flex gap-2">
        <button
          type="button"
          use:pressable
          onclick={() => unavailablePrompt && retryItem(unavailablePrompt)}
          class="press-spring rounded-[10px] px-3 py-1.5 text-[12px] font-bold"
          style="background-color: var(--primary-fill); color: var(--primary-fg);"
        >
          Download again
        </button>
        <button
          type="button"
          use:pressable
          onclick={() => {
            unavailablePrompt = null;
          }}
          class="press-spring rounded-[10px] px-3 py-1.5 text-[12px] font-semibold"
          style="background-color: var(--chip-bg); color: var(--text);"
        >
          Dismiss
        </button>
      </div>
    </div>
  {/if}

  <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
    {#if notificationsStore.items.length === 0}
      <div class="flex min-h-[200px] items-center justify-center text-center">
        <p class="text-[14px] font-bold" style="color: var(--text-muted);">
          {t.notifEmptyTitle}
        </p>
      </div>
    {:else}
      <div class="card-surface overflow-hidden">
        {#each notificationsStore.items as item, idx (item.id)}
          {@const badge = statusBadgeLabel(item)}
          {@const isErrorItem =
            item.kind === "chapter_extraction" &&
            (item.status === "failed" || item.status === "interrupted")}
          <div
            animate:flip={{ duration: flipDuration(180, notificationsStore.items.length) }}
            out:itemExit|local
            class="px-3.5 py-3"
            style={idx > 0 ? "border-top: 1px solid var(--divider);" : ""}
          >
            <div class="flex items-center gap-3">
              <button
                type="button"
                use:pressable
                onclick={() => openItem(item)}
                class="press-spring flex min-w-0 flex-1 items-center gap-3 text-left"
              >
                <div
                  class="h-12 w-9 shrink-0 overflow-hidden rounded-[8px]"
                  style="background-color: var(--surface-inset);"
                >
                  {#if item.coverToken && !failedCovers[item.id]}
                    <img
                      src={imgProxyUrl(item.coverToken)}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      onerror={() => {
                        failedCovers = { ...failedCovers, [item.id]: true };
                      }}
                      class="h-full w-full object-cover"
                    />
                  {:else}
                    <div
                      class="flex h-full w-full items-center justify-center"
                      style="color: var(--text-muted);"
                    >
                      <BookOpen size={15} />
                    </div>
                  {/if}
                </div>

                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    {#if !item.read}
                      <span
                        class="h-2 w-2 shrink-0 rounded-full"
                        style="background-color: var(--primary-fill);"
                      ></span>
                    {/if}
                    <span
                      class="truncate text-[14px] {item.read ? 'font-medium' : 'font-bold'}"
                      style="color: var(--text);"
                    >
                      {item.mangaTitle}
                    </span>
                    {#if badge}
                      <span
                        class="shrink-0 rounded-full px-2 py-0.5 text-[10px] font-bold"
                        style={isErrorItem
                          ? "background-color: var(--chip-bg); color: var(--red-text);"
                          : "background-color: var(--chip-bg); color: var(--primary-fill);"}
                      >
                        {badge}
                      </span>
                    {/if}
                  </div>
                  <div class="mt-0.5 truncate text-[12px]" style="color: var(--text-muted);">
                    {item.chapterName || item.chapterRange}
                  </div>
                  <div class="mt-0.5 text-[11px]" style="color: var(--text-subtle);">
                    {formatTime(item.createdAt)}
                  </div>
                </div>
              </button>

              <button
                type="button"
                use:pressable
                onclick={() => notificationsStore.remove(item.id)}
                aria-label={t.dismissNotification}
                class="press-spring flex h-8 w-8 shrink-0 items-center justify-center rounded-full"
                style="color: var(--text-muted);"
              >
                <X size={14} />
              </button>
            </div>

            {#if isErrorItem}
              <div class="mt-2 flex flex-wrap gap-2 pl-12">
                <button
                  type="button"
                  use:pressable
                  onclick={() => retryItem(item)}
                  class="press-spring inline-flex items-center gap-1.5 rounded-[10px] px-2.5 py-1 text-[11px] font-bold"
                  style="background-color: var(--primary-fill); color: var(--primary-fg);"
                >
                  <RotateCw size={12} />
                  Retry
                </button>
                {#if item.canOpenWebview}
                  <button
                    type="button"
                    use:pressable
                    onclick={() => openInWebView(item)}
                    class="press-spring inline-flex items-center gap-1.5 rounded-[10px] px-2.5 py-1 text-[11px] font-semibold"
                    style="background-color: var(--chip-bg); color: var(--text);"
                  >
                    <ExternalLink size={12} />
                    Open in WebView
                  </button>
                {/if}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
</GlassSheet>
