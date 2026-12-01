<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    id?: string;
    title?: string;
    description?: string;
    flush?: boolean;
    headerAction?: Snippet;
    children: Snippet;
  }

  let {
    id,
    title,
    description,
    flush = true,
    headerAction,
    children,
  }: Props = $props();
</script>

<section {id} class="flex scroll-mt-4 flex-col gap-2">
  {#if title || headerAction}
    <div class="flex min-h-[28px] items-center justify-between gap-3 px-1">
      <div class="min-w-0">
        {#if title}
          <h3
            class="truncate text-[11px] font-semibold tracking-wider uppercase"
            style="color: var(--text-muted);"
          >
            {title}
          </h3>
        {/if}
        {#if description}
          <p class="mt-0.5 truncate text-xs" style="color: var(--text-muted);">
            {description}
          </p>
        {/if}
      </div>
      {#if headerAction}
        <div class="flex shrink-0 items-center gap-1.5">
          {@render headerAction()}
        </div>
      {/if}
    </div>
  {/if}

  <div
    class="overflow-hidden rounded-2xl border {flush ? 'setting-group-rows' : 'p-4'}"
    style="background-color: var(--surface); border-color: var(--border); box-shadow: var(--shadow-sm);"
  >
    {@render children()}
  </div>
</section>

<style>
  .setting-group-rows > :global(* + *) {
    border-top: 1px solid var(--border);
  }
</style>
