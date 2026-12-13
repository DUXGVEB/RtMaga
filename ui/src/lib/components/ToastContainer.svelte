<script lang="ts">
  import { X } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { flipDuration, pressable, toastSlide } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
</script>

{#if toasts.items.length > 0}
  <div
    class="pointer-events-none fixed right-4 left-4 z-[95] flex flex-col items-center gap-2"
    style="bottom: calc(76px + var(--safe-bottom)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
  >
    {#each toasts.items as toast (toast.id)}
      <div
        animate:flip={{ duration: flipDuration(180) }}
        transition:toastSlide|local
        class="glass-toast pointer-events-auto flex w-full max-w-sm items-center gap-3 rounded-[18px] px-4 py-3 text-[13.5px] font-medium"
        style="color: {toast.kind === 'error' ? 'var(--red-text)' : 'var(--text)'};"
      >
        <span class="min-w-0 flex-1 leading-snug">{toast.message}</span>
        <button
          type="button"
          use:pressable
          onclick={() => toasts.dismiss(toast.id)}
          class="press-spring flex h-7 w-7 shrink-0 items-center justify-center rounded-full"
          style="color: var(--text-muted);"
          aria-label={settingsStore.t.dismissNotification}
        >
          <X size={14} />
        </button>
      </div>
    {/each}
  </div>
{/if}
