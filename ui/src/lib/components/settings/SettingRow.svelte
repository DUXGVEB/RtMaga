<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    label: string;
    forId?: string;
    layout?: "row" | "responsive" | "stack";
    danger?: boolean;
    children?: Snippet;
    below?: Snippet;
  }

  let {
    label,
    forId,
    layout = "row",
    danger = false,
    children,
    below,
  }: Props = $props();

  const layoutClass = $derived(
    layout === "stack"
      ? "flex flex-col gap-2.5"
      : "flex items-center justify-between gap-3"
  );
</script><div class="px-4 py-3">
  <div class="setting-row-main min-h-[28px] {layoutClass}" data-row-layout={layout}>
    <div class="min-w-0 flex-1">
      {#if forId}
        <label
          for={forId}
          data-danger={danger ? "true" : undefined}
          class="setting-row-label block cursor-pointer text-[14px] leading-snug font-semibold"
          style="color: {danger ? 'var(--red-text)' : 'var(--text)'};"
        >
          {label}
        </label>
      {:else}
        <div
          data-danger={danger ? "true" : undefined}
          class="setting-row-label text-[14px] leading-snug font-semibold"
          style="color: {danger ? 'var(--red-text)' : 'var(--text)'};"
        >
          {label}
        </div>
      {/if}
    </div>

    {#if children}
      <div
        class="setting-row-control flex shrink-0 items-center gap-2 {layout === 'stack'
          ? 'w-full flex-wrap'
          : 'justify-end'}"
      >
        {@render children()}
      </div>
    {/if}
  </div>

  {#if below}
    <div class="mt-3">
      {@render below()}
    </div>
  {/if}
</div>
