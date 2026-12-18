<script lang="ts">
  import { ArrowLeft } from "lucide-svelte";
  import type { Snippet } from "svelte";
  import { pressable } from "../motion";

  let {
    title,
    subtitle = "",
    onBack,
    backLabel = "Back",
    actions,
    floating = true,
  }: {
    title: string;
    subtitle?: string;
    onBack: () => void;
    backLabel?: string;
    actions?: Snippet;
    floating?: boolean;
  } = $props();
</script>

<div
  class="glass-topbar-shell z-30 shrink-0"
  style="padding-top: calc(8px + var(--safe-top)); padding-left: max(12px, var(--safe-left)); padding-right: max(12px, var(--safe-right)); padding-bottom: 8px;"
>
  <header
    class="glass-topbar-inner {floating ? 'glass-strong glass-topbar-pill rounded-full' : 'glass-strong glass-topbar-pill rounded-[22px]'} flex min-h-[52px] items-center gap-2 px-2 py-1.5"
  >
    <button
      type="button"
      use:pressable
      onclick={onBack}
      aria-label={backLabel}
      class="press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-full"
      style="background-color: var(--accent-soft); color: var(--text);"
    >
      <ArrowLeft size={18} strokeWidth={2.1} />
    </button>

    <div class="min-w-0 flex-1 px-1">
      <div class="truncate text-[14px] font-bold leading-tight" style="color: var(--text);">
        {title}
      </div>
      {#if subtitle}
        <div class="truncate text-[11px] font-medium leading-tight mt-0.5" style="color: var(--text-muted);">
          {subtitle}
        </div>
      {/if}
    </div>

    {#if actions}
      <div class="flex shrink-0 items-center gap-1">
        {@render actions()}
      </div>
    {/if}
  </header>
</div>
