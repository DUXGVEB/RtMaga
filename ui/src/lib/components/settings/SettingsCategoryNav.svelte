<script lang="ts">
  import {
    BookOpen,
    ChevronRight,
    CircleDot,
    HardDrive,
    Shield,
    SlidersHorizontal,
    Wrench,
  } from "lucide-svelte";
  import type { Snippet } from "svelte";
  import HandPhoneIcon from "../HandPhoneIcon.svelte";
  import type { SettingsCategoryMeta, SettingsTabKey } from "./types";

  interface Props {
    categories: SettingsCategoryMeta[];
    activeTab: SettingsTabKey;
    variant: "sidebar" | "mobile-list";
    ariaLabel: string;
    onSelect: (tab: SettingsTabKey) => void;
    footer?: Snippet;
  }

  let {
    categories,
    activeTab,
    variant,
    ariaLabel,
    onSelect,
    footer,
  }: Props = $props();

  const CATEGORY_ACCENT: Record<SettingsTabKey, string> = {
    general: "#3b82f6",
    reader: "#10b981",
    floating: "#8b5cf6",
    accessibility: "#f59e0b",
    network: "#06b6d4",
    storage: "#f43f5e",
    system: "#6366f1",
  };
</script>

{#snippet categoryIcon(id: SettingsTabKey, active: boolean)}
  {@const size = variant === "sidebar" ? 16 : 17}
  {@const strokeWidth = active && variant === "sidebar" ? 2.15 : 1.8}
  {#if id === "general"}
    <SlidersHorizontal {size} {strokeWidth} aria-hidden="true" />
  {:else if id === "reader"}
    <BookOpen {size} {strokeWidth} aria-hidden="true" />
  {:else if id === "floating"}
    <CircleDot {size} {strokeWidth} aria-hidden="true" />
  {:else if id === "accessibility"}
    <HandPhoneIcon {size} {strokeWidth} />
  {:else if id === "network"}
    <Shield {size} {strokeWidth} aria-hidden="true" />
  {:else if id === "storage"}
    <HardDrive {size} {strokeWidth} aria-hidden="true" />
  {:else}
    <Wrench {size} {strokeWidth} aria-hidden="true" />
  {/if}
{/snippet}

{#if variant === "sidebar"}
  <nav aria-label={ariaLabel} class="flex flex-col gap-1">
    {#each categories as cat (cat.id)}
      {@const active = activeTab === cat.id}
      {@const color = CATEGORY_ACCENT[cat.id]}
      <button
        type="button"
        onclick={() => onSelect(cat.id)}
        aria-current={active ? "page" : undefined}
        class="sidebar-item"
        class:sidebar-item-active={active}
      >
        <span
          class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg"
          style="background-color: color-mix(in srgb, {color} 15%, transparent); color: {color};"
        >
          {@render categoryIcon(cat.id, active)}
        </span>
        <span class="min-w-0 flex-1 truncate">{cat.label}</span>
      </button>
    {/each}

    {#if footer}
      <div class="mt-3 border-t pt-3" style="border-color: var(--border);">
        {@render footer()}
      </div>
    {/if}
  </nav>
{:else}
  <nav
    aria-label={ariaLabel}
    class="overflow-hidden rounded-2xl border"
    style="border-color: var(--border); background-color: var(--surface); box-shadow: var(--shadow-sm);"
  >
    {#each categories as cat, idx (cat.id)}
      {@const color = CATEGORY_ACCENT[cat.id]}
      <button
        type="button"
        onclick={() => onSelect(cat.id)}
        class="mobile-row"
        class:mobile-row-divider={idx > 0}
      >
        <span
          class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border"
          style="border-color: color-mix(in srgb, {color} 28%, transparent); background-color: color-mix(in srgb, {color} 14%, var(--surface-subtle)); color: {color};"
        >
          {@render categoryIcon(cat.id, false)}
        </span>
        <div class="min-w-0 flex-1">
          <div class="truncate text-sm font-semibold" style="color: var(--text);">
            {cat.label}
          </div>
          <div class="mt-0.5 truncate text-xs" style="color: var(--text-muted);">
            {cat.summary}
          </div>
        </div>
        <ChevronRight size={16} aria-hidden="true" class="shrink-0" style="color: var(--text-muted);" />
      </button>
    {/each}
  </nav>
{/if}

<style>
  .sidebar-item {
    display: flex;
    width: 100%;
    min-height: 2.6rem;
    align-items: center;
    gap: 0.65rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid transparent;
    border-radius: 0.75rem;
    background: transparent;
    color: var(--text-muted);
    font-size: 0.85rem;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition:
      background-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1)),
      border-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1)),
      color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1));
  }

  .sidebar-item:hover {
    background-color: var(--surface-hover);
    color: var(--text);
  }

  .sidebar-item-active {
    border-color: color-mix(in srgb, var(--accent) 28%, var(--border));
    background-color: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .sidebar-item-active:hover {
    background-color: var(--accent-soft);
    color: var(--accent);
  }

  .mobile-row {
    display: flex;
    width: 100%;
    min-height: 3.75rem;
    align-items: center;
    gap: 0.8rem;
    padding: 0.75rem 1rem;
    border: none;
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1));
  }

  .mobile-row-divider {
    border-top: 1px solid var(--border);
  }

  .mobile-row:hover {
    background-color: var(--surface-hover);
  }

  .mobile-row:active {
    background-color: var(--surface-subtle);
  }
</style>
