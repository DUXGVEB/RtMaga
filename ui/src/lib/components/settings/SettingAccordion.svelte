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
  <div class="flex items-center">
    <button
      type="button"
      onclick={() => {
        open = !open;
      }}
      aria-expanded={open}
      aria-controls={panelId}
      class="accordion-trigger flex min-h-[54px] min-w-0 flex-1 items-center justify-between gap-3 px-4 py-3.5 text-left"
    >
      <div class="min-w-0 flex-1">
        <div class="text-sm leading-snug font-semibold" style="color: var(--text);">
          {title}
        </div>
        {#if description}
          <p class="mt-0.5 truncate text-xs leading-snug" style="color: var(--text-muted);">
            {description}
          </p>
        {/if}
      </div>

      <div class="flex shrink-0 items-center gap-2">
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
      </div>
    </button>

    {#if headerAction}
      <div class="flex shrink-0 items-center pr-3">
        {@render headerAction()}
      </div>
    {/if}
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

  .accordion-trigger:hover {
    background-color: var(--surface-hover);
  }

  .accordion-rows > :global(* + *) {
    border-top: 1px solid var(--border);
  }
</style>
