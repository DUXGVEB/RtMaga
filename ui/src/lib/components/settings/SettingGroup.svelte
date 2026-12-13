<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    id?: string;
    title?: string;
    flush?: boolean;
    headerAction?: Snippet;
    children: Snippet;
  }

  let {
    id,
    title,
    flush = true,
    headerAction,
    children,
  }: Props = $props();
</script>

<section {id} class="flex scroll-mt-4 flex-col gap-2">
  {#if title || headerAction}
    <div class="flex min-h-[28px] items-center justify-between gap-3 px-1">
      {#if title}
        <h3
          class="min-w-0 truncate text-[12px] font-bold tracking-wide uppercase"
          style="color: var(--text-muted);"
        >
          {title}
        </h3>
      {:else}
        <span></span>
      {/if}
      {#if headerAction}
        <div class="flex shrink-0 items-center gap-1.5">
          {@render headerAction()}
        </div>
      {/if}
    </div>
  {/if}

  <div class="card-surface overflow-hidden {flush ? 'setting-group-rows' : 'p-4'}">
    {@render children()}
  </div>
</section>

<style>
  .setting-group-rows > :global(* + *) {
    border-top: 1px solid var(--divider);
  }
</style>
