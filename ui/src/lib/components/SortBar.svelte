<script lang="ts">
  import { ArrowDownUp, Check, ChevronDown } from "lucide-svelte";
  import { glassMenu, pressable } from "../motion";
  import { router } from "../stores/router.svelte";

  export interface SortOption {
    id: string;
    label: string;
  }

  let {
    variant = "icon",
    prefix = "Sort",
    options,
    value,
    direction,
    directionLabels = { desc: "Descending", asc: "Ascending" },
    onSelect,
    onToggleDirection,
  }: {
    variant?: "icon" | "colon";
    prefix?: string;
    options: readonly SortOption[];
    value: string;
    direction?: "asc" | "desc";
    directionLabels?: { desc: string; asc: string };
    onSelect: (id: string) => void;
    onToggleDirection?: (dir: "asc" | "desc") => void;
  } = $props();

  let open = $state(false);
  const currentLabel = $derived(options.find((o) => o.id === value)?.label ?? options[0]?.label ?? "");

  $effect(() => {
    if (!open) return;
    return router.registerBackInterceptor(() => {
      if (open) {
        open = false;
        return true;
      }
      return false;
    });
  });

  function pick(id: string) {
    onSelect(id);
    open = false;
  }

  function pickDir(dir: "asc" | "desc") {
    onToggleDirection?.(dir);
    open = false;
  }
</script>

<div class="relative inline-flex items-center">
  <button
    type="button"
    use:pressable
    onclick={() => {
      open = !open;
    }}
    aria-expanded={open}
    class="press-spring inline-flex min-h-[34px] items-center gap-1.5 text-[13px]"
  >
    {#if variant === "icon"}
      <ArrowDownUp size={15} strokeWidth={1.9} style="color: var(--text-muted);" />
      <span style="color: var(--text-muted);">{prefix}</span>
    {:else}
      <span style="color: var(--text-muted);">{prefix}:</span>
    {/if}
    <span class="font-bold" style="color: var(--text);">{currentLabel}</span>
    <ChevronDown
      size={14}
      strokeWidth={2.2}
      class="chevron-rot"
      data-open={open}
      style="color: var(--text);"
    />
  </button>

  {#if open}
    <button
      type="button"
      aria-label="Close"
      onclick={() => {
        open = false;
      }}
      class="fixed inset-0 z-30 bg-transparent"
    ></button>

    <div
      transition:glassMenu|local={{ origin: "top left", duration: 220 }}
      role="menu"
      class="glass-menu absolute top-full left-0 z-40 mt-1.5 min-w-[184px] overflow-hidden rounded-[20px] py-1.5"
    >
      {#each options as opt (opt.id)}
        {@const active = opt.id === value}
        <button
          type="button"
          role="menuitemradio"
          aria-checked={active}
          onclick={() => pick(opt.id)}
          class="flex w-full items-center justify-between gap-3 px-4 py-2.5 text-left text-[14px]"
          style="color: var(--text); font-weight: {active ? 700 : 500};"
        >
          <span>{opt.label}</span>
          {#if active}
            <Check size={15} strokeWidth={2.4} />
          {/if}
        </button>
      {/each}

      {#if direction && onToggleDirection}
        <div class="my-1 h-px mx-3" style="background-color: var(--divider);"></div>
        <button
          type="button"
          role="menuitemradio"
          aria-checked={direction === "desc"}
          onclick={() => pickDir("desc")}
          class="flex w-full items-center justify-between gap-3 px-4 py-2.5 text-left text-[14px]"
          style="color: var(--text); font-weight: {direction === 'desc' ? 700 : 500};"
        >
          <span>{directionLabels.desc}</span>
          {#if direction === "desc"}
            <Check size={15} strokeWidth={2.4} />
          {/if}
        </button>
        <button
          type="button"
          role="menuitemradio"
          aria-checked={direction === "asc"}
          onclick={() => pickDir("asc")}
          class="flex w-full items-center justify-between gap-3 px-4 py-2.5 text-left text-[14px]"
          style="color: var(--text); font-weight: {direction === 'asc' ? 700 : 500};"
        >
          <span>{directionLabels.asc}</span>
          {#if direction === "asc"}
            <Check size={15} strokeWidth={2.4} />
          {/if}
        </button>
      {/if}
    </div>
  {/if}
</div>
