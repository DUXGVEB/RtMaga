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
  const tooltip = $derived(
    resolvedState === "wait_free" && waitFreeAt?.trim()
      ? t.chapterAccessWaitFreeUntil(waitFreeAt.trim())
      : label
  );
  const badgeStyle = $derived(
    resolvedState === "locked"
      ? "background-color: rgba(239, 68, 68, 0.13); border-color: rgba(239, 68, 68, 0.3); color: var(--danger);"
      : resolvedState === "wait_free"
        ? "background-color: rgba(245, 158, 11, 0.14); border-color: rgba(245, 158, 11, 0.34); color: #d97706;"
        : "background-color: rgba(16, 185, 129, 0.12); border-color: rgba(16, 185, 129, 0.28); color: #10b981;"
  );
</script>

{#if visible}
  <span
    title={tooltip}
    aria-label={tooltip}
    class="inline-flex shrink-0 items-center whitespace-nowrap rounded-md border font-semibold leading-none {compact
      ? 'gap-1 px-1.5 py-0.5 text-[10px]'
      : 'gap-1.5 px-2 py-0.5 text-[11px]'} {className}"
    style={badgeStyle}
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
