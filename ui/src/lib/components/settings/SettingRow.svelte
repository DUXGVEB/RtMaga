<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    label: string;
    description?: string;
    forId?: string;
    layout?: "row" | "responsive" | "stack";
    danger?: boolean;
    children?: Snippet;
    below?: Snippet;
  }

  let {
    label,
    description,
    forId,
    layout = "row",
    danger = false,
    children,
    below,
  }: Props = $props();

  const layoutClass = $derived(
    layout === "stack"
      ? "flex flex-col gap-2.5"
      : layout === "responsive"
        ? "flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between sm:gap-4"
        : "flex items-center justify-between gap-3"
  );
</script>

<div class="px-4 py-3.5">
  <div class="min-h-[28px] {layoutClass}">
    <div class="min-w-0 flex-1">
      {#if forId}
        <label
          for={forId}
          class="block cursor-pointer text-sm leading-snug font-medium"
          style="color: {danger ? 'var(--danger)' : 'var(--text)'};"
        >
          {label}
        </label>
      {:else}
        <div
          class="text-sm leading-snug font-medium"
          style="color: {danger ? 'var(--danger)' : 'var(--text)'};"
        >
          {label}
        </div>
      {/if}
      {#if description}
        <p
          class="mt-0.5 text-xs leading-snug"
          style="color: var(--text-muted);"
        >
          {description}
        </p>
      {/if}
    </div>

    {#if children}
      <div
        class="flex shrink-0 items-center gap-2 {layout === 'stack'
          ? 'w-full flex-wrap'
          : layout === 'responsive'
            ? 'w-full sm:w-auto sm:justify-end'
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
