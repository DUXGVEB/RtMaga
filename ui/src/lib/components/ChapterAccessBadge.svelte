<script lang="ts">
  import { Clock, Lock } from "lucide-svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import type { ChapterAccessState } from "../types";

  let {
    accessState = "free",
    waitFreeAt = null,
    showFree = false,
    compact = false,
    iconOnly = false,
    class: className = "",
  }: {
    accessState?: ChapterAccessState | null;
    waitFreeAt?: string | null;
    showFree?: boolean;
    compact?: boolean;
    iconOnly?: boolean;
    class?: string;
  } = $props();

  const t = $derived(settingsStore.t);
  const resolvedState = $derived<ChapterAccessState>(accessState ?? "free");
  const visible = $derived(resolvedState !== "free" || showFree);
  const label = $derived(
    resolvedState === "locked"
      ? t.chapterAccessLocked
      : resolvedState === "wait_free"
        ? t.chapterAccessWaitFree
        : t.chapterAccessFree
  );
  const ariaLabel = $derived(
    resolvedState === "wait_free" && waitFreeAt?.trim()
      ? t.chapterAccessWaitFreeUntil(waitFreeAt.trim())
      : label
  );
</script>

{#if visible}
  <span
    aria-label={ariaLabel}
    class="{resolvedState === 'locked'
      ? 'chip-red-text'
      : 'chip-neutral'} shrink-0 whitespace-nowrap leading-none {compact
      ? 'gap-1 px-2 py-0.5 text-[10px]'
      : 'gap-1.5 px-2.5 py-1 text-[11px]'} {className}"
  >
    {#if resolvedState === "locked"}
      <Lock size={compact ? 10 : 12} class="shrink-0" aria-hidden="true" />
    {:else if resolvedState === "wait_free"}
      <Clock size={compact ? 10 : 12} class="shrink-0" aria-hidden="true" />
    {/if}
    {#if !iconOnly || resolvedState === "free"}
      <span>{label}</span>
    {/if}
  </span>
{/if}
