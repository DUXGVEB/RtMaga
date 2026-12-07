<script lang="ts">
  import { ChevronDown } from "lucide-svelte";
  import type { Snippet } from "svelte";
  import { collapseReveal } from "../../motion";

  interface Props {
    id?: string;
    title: string;
    description?: string;
    badge?: string;
    badgeColor?: string;
    open?: boolean;
    flush?: boolean;
    headerAction?: Snippet;
    children: Snippet;
  }

  let {
    id,
    title,
    description,
    badge,
    badgeColor,
    open = $bindable(false),
    flush = false,
    headerAction,
    children,
  }: Props = $props();

  const panelId = $derived(id ? `${id}-panel` : undefined);
</script>

<section
  {id}
  class="scroll-mt-4 overflow-hidden rounded-2xl border"
  style="background-color: var(--surface); border-color: var(--border); box-shadow: var(--shadow-sm);"
>
  <div class="flex min-h-[54px] items-center justify-between gap-2 px-4 py-2.5">
    <div class="flex min-w-0 flex-1 items-center gap-2.5">
      <button
        type="button"
        onclick={() => {
          open = !open;
        }}
        aria-expanded={open}
        aria-controls={panelId}
        class="accordion-trigger min-w-0 py-1 text-left"
      >
        <div class="truncate whitespace-nowrap text-sm leading-snug font-semibold" style="color: var(--text);">
          {title}
        </div>
        {#if description}
          <p class="mt-0.5 truncate text-xs leading-snug" style="color: var(--text-muted);">
            {description}
          </p>
        {/if}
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
      class="accordion-trigger flex shrink-0 items-center gap-2 py-1.5 pl-2"
    >
      {#if badge}
        <span
          class="inline-flex max-w-[10rem] items-center gap-1.5 truncate rounded-full border px-2 py-0.5 text-[11px] font-medium"
          style="border-color: var(--border); background-color: var(--surface-subtle); color: var(--text-muted);"
        >
          {#if badgeColor}
            <span
              class="h-2.5 w-2.5 shrink-0 rounded-full border border-black/15"
              style="background-color: {badgeColor};"
              aria-hidden="true"
            ></span>
          {/if}
          <span class="truncate">{badge}</span>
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
      style="border-color: var(--border);"
    >
      {@render children()}
    </div>
  {/if}
</section>

<style>
  .accordion-trigger {
    background: transparent;
    border: none;
    cursor: pointer;
    transition: background-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1));
  }

  .accordion-rows > :global(* + *) {
    border-top: 1px solid var(--border);
  }
</style>
