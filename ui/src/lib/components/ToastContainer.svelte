<script lang="ts">
  import { X } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { flipDuration, pressable, toastSlide } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
</script>{#if toasts.items.length > 0}
  <div
    class="pointer-events-none fixed right-3 left-3 z-[95] flex flex-col items-center gap-2"
    style="top: calc(10px + var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
  >
    {#each toasts.items as toast (toast.id)}
      <div
        animate:flip={{ duration: flipDuration(180) }}
        transition:toastSlide|local={{ from: "top" }}
        class="dialog-surface pointer-events-auto flex w-full max-w-sm items-start gap-2.5 overflow-hidden rounded-[16px] px-3.5 py-2.5 text-[13px] font-medium"
        style="color: {toast.kind === 'error' ? 'var(--red-text)' : 'var(--text)'};"
      >
        <span class="max-h-36 min-w-0 flex-1 overflow-y-auto break-words leading-snug [overflow-wrap:anywhere]">{toast.message}</span>
        {#if toast.action}
          <button
            type="button"
            use:pressable
            onclick={() => {
              const fn = toast.action?.onClick;
              toasts.dismiss(toast.id);
              fn?.();
            }}
            class="btn-secondary press-spring h-7 shrink-0 rounded-[9px] px-2.5 text-[12px]"
          >
            {toast.action.label}
          </button>
        {/if}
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
