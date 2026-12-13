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
  in:viewReveal|local={{ duration: 165, y: 6 }}
  role="region"
  aria-label={title}
  class="glass-strong mx-auto flex w-full max-w-[348px] flex-col items-center rounded-[24px] text-center {compact
    ? 'gap-3 p-4'
    : 'gap-4 p-6'}"
>
  <span class="icon-tile h-12 w-12 rounded-[14px]" style="color: {isWaitFree ? 'var(--text)' : 'var(--red-text)'};">
    {#if isWaitFree}
      <Clock size={22} />
    {:else}
      <Lock size={22} />
    {/if}
  </span>

  <div class="flex flex-col items-center gap-1.5">
    <ChapterAccessBadge {accessState} {waitFreeAt} />
    <h2 class="text-[17px] font-bold" style="color: var(--text);">
      {title}
    </h2>
    {#if chapterName.trim()}
      <p class="max-w-full truncate text-[12.5px] font-semibold" style="color: var(--text-muted);">
        {chapterName}
      </p>
    {/if}
    <p class="text-[12.5px] leading-relaxed" style="color: var(--text-muted);">
      {description}
    </p>
    {#if isWaitFree && trimmedWaitFreeAt}
      <span class="chip-neutral mt-1 px-2.5 py-1">
        <Clock size={12} />
        <span>{t.chapterAccessWaitFreeUntil(trimmedWaitFreeAt)}</span>
      </span>
    {/if}
    {#if trimmedReason}
      <p class="inset-field mt-1 w-full px-3 py-2 text-[11.5px] leading-relaxed" style="color: var(--text-muted);">
        {trimmedReason}
      </p>
    {/if}
  </div>

  <div class="flex w-full flex-col gap-2 pt-1">
    {#if nextFreeUrl && onNavigateChapter}
      <button
        type="button"
        use:pressable
        onclick={() => onNavigateChapter(nextFreeUrl)}
        class="btn-primary press-spring h-11 w-full rounded-[14px] px-4 text-[13px]"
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
        class="{nextFreeUrl
          ? 'btn-secondary'
          : 'btn-primary'} press-spring h-11 w-full rounded-[14px] px-4 text-[13px]"
      >
        <ArrowLeft size={15} class="shrink-0" />
        <span class="truncate">
          {prevFreeLabel ? `${t.chapterLockPrevFreeBtn}: ${prevFreeLabel}` : t.chapterLockPrevFreeBtn}
        </span>
      </button>
    {/if}

    {#if !hasFreeNeighbor && onNavigateChapter}
      <p class="text-[11.5px]" style="color: var(--text-muted);">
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
          class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3.5 text-[12.5px] disabled:opacity-50"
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
          class="btn-secondary press-spring h-10 rounded-[12px] px-3.5 text-[12.5px]"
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
          class="btn-secondary press-spring h-10 rounded-[12px] px-3.5 text-[12.5px]"
        >
          <ArrowLeft size={13} class="shrink-0" />
          <span>{t.chapterLockBackToManga}</span>
        </button>
      {/if}
    </div>
  </div>
</div>
