<script lang="ts">
  import {
    ArrowLeft,
    ArrowRight,
    Clock,
    ExternalLink,
    Lock,
    RefreshCw,
  } from "lucide-svelte";
  import { api, formatAppError } from "../api";
  import { pressable, viewReveal } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { ChapterAccessState } from "../types";
  import ChapterAccessBadge from "./ChapterAccessBadge.svelte";

  let {
    accessState = "locked",
    chapterName = "",
    chapterUrl = "",
    waitFreeAt = null,
    lockReason = null,
    prevFreeUrl = null,
    nextFreeUrl = null,
    prevFreeLabel = null,
    nextFreeLabel = null,
    compact = false,
    onNavigateChapter,
    onOpenExternal,
    onBack,
    onRetry,
  }: {
    accessState?: ChapterAccessState;
    chapterName?: string;
    chapterUrl?: string;
    waitFreeAt?: string | null;
    lockReason?: string | null;
    prevFreeUrl?: string | null;
    nextFreeUrl?: string | null;
    prevFreeLabel?: string | null;
    nextFreeLabel?: string | null;
    compact?: boolean;
    onNavigateChapter?: (chapterUrl: string) => void;
    onOpenExternal?: (url: string) => void;
    onBack?: () => void;
    onRetry?: () => void;
  } = $props();

  let openingExternal = $state(false);

  const t = $derived(settingsStore.t);
  const isWaitFree = $derived(accessState === "wait_free");
  const title = $derived(isWaitFree ? t.chapterLockWaitFreeTitle : t.chapterLockLockedTitle);
  const description = $derived(isWaitFree ? t.chapterLockWaitFreeDesc : t.chapterLockLockedDesc);
  const trimmedWaitFreeAt = $derived(waitFreeAt?.trim() ?? "");
  const trimmedReason = $derived(lockReason?.trim() ?? "");
  const canOpenExternal = $derived(/^https?:\/\//i.test(chapterUrl.trim()));
  const hasFreeNeighbor = $derived(Boolean((prevFreeUrl || nextFreeUrl) && onNavigateChapter));

  async function handleOpenExternal() {
    const target = chapterUrl.trim();
    if (!target || openingExternal) return;
    if (onOpenExternal) {
      onOpenExternal(target);
      return;
    }
    openingExternal = true;
    try {
      await api.openExternalUrl(target);
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error");
    } finally {
      openingExternal = false;
    }
  }
</script>

<div
  in:viewReveal|local={{ duration: 160, y: 6 }}
  role="region"
  aria-label={title}
  class="mx-auto flex w-full max-w-lg flex-col items-center rounded-2xl border text-center {compact
    ? 'gap-3.5 p-4'
    : 'gap-4 p-6 sm:p-8'}"
  style="background-color: var(--surface); border-color: {isWaitFree
    ? 'rgba(245, 158, 11, 0.35)'
    : 'rgba(239, 68, 68, 0.3)'}; box-shadow: var(--shadow-md);"
>
  <div
    class="flex h-12 w-12 items-center justify-center rounded-2xl border"
    style="background-color: {isWaitFree
      ? 'rgba(245, 158, 11, 0.14)'
      : 'rgba(239, 68, 68, 0.12)'}; border-color: {isWaitFree
      ? 'rgba(245, 158, 11, 0.3)'
      : 'rgba(239, 68, 68, 0.25)'}; color: {isWaitFree ? '#d97706' : 'var(--danger)'};"
    aria-hidden="true"
  >
    {#if isWaitFree}
      <Clock size={22} />
    {:else}
      <Lock size={22} />
    {/if}
  </div>

  <div class="flex flex-col items-center gap-1.5">
    <ChapterAccessBadge {accessState} {waitFreeAt} />
    <h2 class="text-base font-bold tracking-tight sm:text-lg" style="color: var(--text);">
      {title}
    </h2>
    {#if chapterName.trim()}
      <p class="max-w-full truncate text-xs font-semibold" style="color: var(--text-muted);">
        {chapterName}
      </p>
    {/if}
    <p class="max-w-md text-xs leading-relaxed sm:text-sm" style="color: var(--text-muted);">
      {description}
    </p>
    {#if isWaitFree && trimmedWaitFreeAt}
      <div
        class="mt-1 inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-semibold"
        style="background-color: rgba(245, 158, 11, 0.1); border-color: rgba(245, 158, 11, 0.28); color: #d97706;"
      >
        <Clock size={13} class="shrink-0" aria-hidden="true" />
        <span>{t.chapterAccessWaitFreeUntil(trimmedWaitFreeAt)}</span>
      </div>
    {/if}
    {#if trimmedReason}
      <p
        class="mt-1 max-w-md rounded-xl border px-3 py-1.5 text-[11px] leading-relaxed"
        style="border-color: var(--border); background-color: var(--surface-subtle); color: var(--text-muted);"
      >
        {trimmedReason}
      </p>
    {/if}
  </div>

  <div class="flex w-full flex-col gap-2 pt-1 sm:w-auto sm:min-w-[260px]">
    {#if nextFreeUrl && onNavigateChapter}
      <button
        type="button"
        use:pressable
        onclick={() => onNavigateChapter(nextFreeUrl)}
        class="btn-3d btn-3d-accent inline-flex min-h-[42px] w-full items-center justify-center gap-2 rounded-xl px-4 py-2 text-xs font-semibold sm:text-sm"
      >
        <span class="truncate">
          {nextFreeLabel ? `${t.chapterLockNextFreeBtn}: ${nextFreeLabel}` : t.chapterLockNextFreeBtn}
        </span>
        <ArrowRight size={15} class="shrink-0" />
      </button>
    {/if}

    {#if prevFreeUrl && onNavigateChapter}
      <button
        type="button"
        use:pressable
        onclick={() => onNavigateChapter(prevFreeUrl)}
        class="btn-3d {nextFreeUrl
          ? 'btn-3d-surface'
          : 'btn-3d-accent'} inline-flex min-h-[40px] w-full items-center justify-center gap-2 rounded-xl px-4 py-2 text-xs font-semibold sm:text-sm"
      >
        <ArrowLeft size={15} class="shrink-0" />
        <span class="truncate">
          {prevFreeLabel ? `${t.chapterLockPrevFreeBtn}: ${prevFreeLabel}` : t.chapterLockPrevFreeBtn}
        </span>
      </button>
    {/if}

    {#if !hasFreeNeighbor && onNavigateChapter}
      <p class="text-[11px]" style="color: var(--text-muted);">
        {t.chapterLockNoFreeChapters}
      </p>
    {/if}

    <div class="flex flex-wrap items-center justify-center gap-2 pt-0.5">
      {#if canOpenExternal}
        <button
          type="button"
          use:pressable
          disabled={openingExternal}
          onclick={() => void handleOpenExternal()}
          class="btn-3d btn-3d-surface inline-flex min-h-[38px] flex-1 items-center justify-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-semibold disabled:opacity-50 sm:flex-initial"
          style="border-color: var(--accent); background-color: var(--accent-soft); color: var(--accent);"
        >
          <ExternalLink size={14} class="shrink-0" />
          <span>{t.chapterLockOpenSourceBtn}</span>
        </button>
      {/if}

      {#if onRetry}
        <button
          type="button"
          use:pressable
          onclick={onRetry}
          class="btn-3d btn-3d-surface inline-flex min-h-[38px] items-center justify-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-medium"
        >
          <RefreshCw size={13} class="shrink-0" />
          <span>{t.retry}</span>
        </button>
      {/if}

      {#if onBack}
        <button
          type="button"
          use:pressable
          onclick={onBack}
          class="btn-3d btn-3d-subtle inline-flex min-h-[38px] items-center justify-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-medium"
          style="color: var(--text-muted);"
        >
          <ArrowLeft size={13} class="shrink-0" />
          <span>{t.chapterLockBackToManga}</span>
        </button>
      {/if}
    </div>
  </div>
</div>
