<script lang="ts">
  import { Check, Pencil, UserPlus, X } from "lucide-svelte";
  import { toastSlide } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import type { NewCharacterCandidate } from "../types";

  let {
    candidate = null,
    onAdd,
    onDismiss,
  }: {
    candidate?: NewCharacterCandidate | null;
    onAdd: (editedName: string, editedPronouns: string) => void | Promise<void>;
    onDismiss: () => void;
  } = $props();

  const t = $derived(settingsStore.t);

  let editing = $state(false);
  let draftName = $state("");
  let draftPronouns = $state("");
  let saving = $state(false);

  $effect(() => {
    if (candidate) {
      editing = false;
      draftName = candidate.translatedName || candidate.rawName;
      draftPronouns = candidate.pronouns || "";
      saving = false;
    }
  });

  $effect(() => {
    if (!candidate || editing || saving) return;
    const timer = window.setTimeout(() => {
      onDismiss();
    }, 5000);
    return () => window.clearTimeout(timer);
  });

  const promptText = $derived.by(() => {
    if (!candidate) return "";
    const name = candidate.translatedName || candidate.rawName;
    const pronouns = candidate.pronouns || "?";
    return t.aiNewCharPrompt
      .replace("{name}", name)
      .replace("{pronouns}", pronouns);
  });

  function stopEvt(e: Event) {
    e.stopPropagation();
  }

  async function handleConfirm() {
    if (!candidate || saving) return;
    saving = true;
    try {
      const finalName = draftName.trim() || candidate.translatedName || candidate.rawName;
      const finalPronouns = draftPronouns.trim() || candidate.pronouns || "";
      await onAdd(finalName, finalPronouns);
    } finally {
      saving = false;
    }
  }
</script>

{#if candidate}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    transition:toastSlide|local={{ duration: 175 }}
    role="status"
    aria-live="polite"
    onpointerdown={stopEvt}
    ontouchstart={stopEvt}
    onclick={stopEvt}
    onwheel={stopEvt}
    class="popover-surface fixed bottom-18 left-1/2 z-45 flex w-[min(92vw,24rem)] -translate-x-1/2 flex-col gap-2.5 rounded-2xl px-3.5 py-3 text-xs"
    style="color: var(--text);"
  >
    <div class="flex items-start justify-between gap-2">
      <div class="flex items-start gap-2">
        <UserPlus size={15} class="mt-0.5 shrink-0" style="color: var(--accent);" />
        <p class="leading-snug font-medium" style="color: var(--text);">{promptText}</p>
      </div>
      <button
        type="button"
        onclick={onDismiss}
        class="gpu-press -mt-0.5 -mr-1 flex h-8 w-8 shrink-0 items-center justify-center rounded-xl transition-colors"
        style="color: var(--text-muted); background: var(--surface-subtle);"
        aria-label={t.cancel}
      >
        <X size={14} />
      </button>
    </div>

    {#if editing}
      <div class="flex flex-col gap-2 pt-0.5">
        <div class="grid grid-cols-2 gap-1.5">
          <input
            type="text"
            bind:value={draftName}
            placeholder={t.aiNewCharNamePlaceholder}
            class="min-h-[34px] w-full rounded-lg border px-2.5 py-1 text-[11px] outline-none focus:border-[var(--accent)]"
            style="border-color: var(--border); background: var(--surface-subtle); color: var(--text);"
          />
          <input
            type="text"
            bind:value={draftPronouns}
            placeholder={t.aiNewCharPronounsPlaceholder}
            class="min-h-[34px] w-full rounded-lg border px-2.5 py-1 text-[11px] outline-none focus:border-[var(--accent)]"
            style="border-color: var(--border); background: var(--surface-subtle); color: var(--text);"
          />
        </div>
        <div class="flex items-center justify-end gap-1.5">
          <button
            type="button"
            onclick={() => (editing = false)}
            class="gpu-press min-h-[34px] rounded-xl border px-3 py-1 text-[11px] font-medium"
            style="border-color: var(--border); background: var(--surface-subtle); color: var(--text);"
          >
            {t.cancel}
          </button>
          <button
            type="button"
            disabled={saving}
            onclick={handleConfirm}
            class="gpu-press flex min-h-[34px] items-center gap-1 rounded-xl px-3 py-1 text-[11px] font-semibold disabled:opacity-50"
            style="background: var(--accent); color: var(--accent-fg);"
          >
            <Check size={12} />
            <span>{t.aiNewCharAdd}</span>
          </button>
        </div>
      </div>
    {:else}
      <div class="flex items-center justify-end gap-1.5">
        <button
          type="button"
          onclick={() => (editing = true)}
          class="gpu-press flex min-h-[34px] items-center gap-1.5 rounded-xl border px-3 py-1 text-[11px] font-medium"
          style="border-color: var(--border); background: var(--surface-subtle); color: var(--text);"
        >
          <Pencil size={11} />
          <span>{t.aiNewCharEdit}</span>
        </button>
        <button
          type="button"
          disabled={saving}
          onclick={handleConfirm}
          class="gpu-press flex min-h-[34px] items-center gap-1.5 rounded-xl px-3 py-1 text-[11px] font-semibold disabled:opacity-50"
          style="background: var(--accent); color: var(--accent-fg);"
        >
          <Check size={12} />
          <span>{t.aiNewCharAdd}</span>
        </button>
      </div>
    {/if}
  </div>
{/if}
