<script lang="ts">
  import { ChevronDown } from "lucide-svelte";
  import type { Snippet } from "svelte";
  import { pressable } from "../../motion";
  import CollapsiblePanel from "../CollapsiblePanel.svelte";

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
  <div class="setting-accordion-header flex min-h-[54px] items-center justify-between gap-2 px-2 py-1.5">
    <button
      type="button"
      use:pressable
      onclick={() => {
        open = !open;
      }}
      aria-expanded={open}
      aria-controls={panelId}
      class="setting-accordion-lead press-spring press-row flex min-w-0 flex-1 items-center justify-between gap-2.5 rounded-[14px] px-2.5 py-2 text-left"
    >
      <span class="min-w-0 flex-1 truncate text-[14px] font-bold leading-snug" style="color: var(--text);">
        {title}
      </span>

      <span class="flex shrink-0 items-center gap-2">
        {#if badge}
          <span class="chip-neutral max-w-[8rem] truncate px-2.5 py-0.5">
            {badge}
          </span>
        {/if}
        <ChevronDown
          size={16}
          aria-hidden="true"
          class="chevron-rot shrink-0"
          data-open={open ? "true" : "false"}
          style="color: var(--text-muted);"
        />
      </span>
    </button>

    {#if headerAction}
      <div class="flex shrink-0 items-center pr-1.5">
        {@render headerAction()}
      </div>
    {/if}
  </div>

  <CollapsiblePanel
    {open}
    id={panelId}
    contentClass="border-t {flush ? 'accordion-rows' : 'p-4'}"
    contentStyle="border-color: var(--divider);"
  >
    {@render children()}
  </CollapsiblePanel>
</section>
