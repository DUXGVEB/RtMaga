<script lang="ts">
  import { ChevronDown } from "lucide-svelte";
  import type { Snippet } from "svelte";
  import { collapseReveal } from "../../motion";

  interface Props {
    id?: string;
    title: string;
    badge?: string;
    open?: boolean;
    flush?: boolean;
    headerAction?: Snippet;
    children: Snippet;
  }

  let {
    id,
    title,
    badge,
    open = $bindable(false),
    flush = false,
    headerAction,
    children,
  }: Props = $props();

  const panelId = $derived(id ? `${id}-panel` : undefined);
</script>

<section {id} class="card-surface scroll-mt-4 overflow-hidden">
  <div class="flex min-h-[56px] items-center justify-between gap-2 px-4 py-2.5">
    <div class="flex min-w-0 flex-1 items-center gap-2.5">
      <button
        type="button"
        onclick={() => {
          open = !open;
        }}
        aria-expanded={open}
        aria-controls={panelId}
        class="min-w-0 flex-1 py-1 text-left"
      >
        <div class="truncate text-[14px] font-bold" style="color: var(--text);">
          {title}
        </div>
      </button>

      {#if headerAction}
        <div class="flex shrink-0 items-center">
          {@render headerAction()}
        </div>
      {/if}
    </div>

    <button
      type="button"
      onclick={() => {
        open = !open;
      }}
      aria-expanded={open}
      aria-controls={panelId}
      aria-label={title}
      class="flex shrink-0 items-center gap-2 py-1.5 pl-2"
    >
      {#if badge}
        <span class="chip-neutral max-w-[10rem] truncate px-2.5 py-0.5">
          {badge}
        </span>
      {/if}
      <ChevronDown
        size={16}
        aria-hidden="true"
        class="chevron-rot shrink-0"
        data-open={open}
        style="color: var(--text-muted);"
      />
    </button>
  </div>

  {#if open}
    <div
      id={panelId}
      transition:collapseReveal|local
      class="border-t {flush ? 'accordion-rows' : 'p-4'}"
      style="border-color: var(--divider);"
    >
      {@render children()}
    </div>
  {/if}
</section>

<style>
  .accordion-rows > :global(* + *) {
    border-top: 1px solid var(--divider);
  }
</style>
