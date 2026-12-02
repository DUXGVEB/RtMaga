<script lang="ts">
  import { Check, Pencil, UserPlus, X } from "lucide-svelte";
  import { fly } from "svelte/transition";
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
  <div
    transition:fly|local={{ y: 16, duration: 180 }}
    role="status"
    aria-live="polite"
    class="glass-chrome fixed bottom-18 left-1/2 z-45 flex w-[min(92vw,24rem)] -translate-x-1/2 flex-col gap-2 rounded-2xl border px-3.5 py-2.5 text-xs"
    style="border-color: var(--border); box-shadow: var(--shadow-lg);"
  >
    <div class="flex items-start justify-between gap-2">
      <div class="flex items-start gap-2">
        <UserPlus size={14} class="mt-0.5 shrink-0" style="color: var(--accent);" />
        <p class="leading-snug" style="color: var(--text-primary);">{promptText}</p>
      </div>
      <button
        type="button"
        onclick={onDismiss}
        class="gpu-press -mr-1 flex h-6 w-6 shrink-0 items-center justify-center rounded-lg opacity-65 hover:opacity-100"
        aria-label={t.cancel}
      >
        <X size={13} />
      </button>
    </div>

    {#if editing}
      <div class="flex flex-col gap-1.5 pt-0.5">
        <div class="grid grid-cols-2 gap-1.5">
          <input
            type="text"
            bind:value={draftName}
            placeholder={t.aiNewCharNamePlaceholder}
            class="w-full rounded-lg border px-2 py-1 text-[11px] outline-none"
            style="border-color: var(--border); background: var(--bg-subtle); color: var(--text-primary);"
          />
          <input
            type="text"
            bind:value={draftPronouns}
            placeholder={t.aiNewCharPronounsPlaceholder}
            class="w-full rounded-lg border px-2 py-1 text-[11px] outline-none"
            style="border-color: var(--border); background: var(--bg-subtle); color: var(--text-primary);"
          />
        </div>
        <div class="flex items-center justify-end gap-1.5">
          <button
            type="button"
            onclick={() => (editing = false)}
            class="gpu-press rounded-lg px-2.5 py-1 text-[11px] font-medium opacity-80 hover:opacity-100"
            style="background: var(--bg-subtle);"
          >
            {t.cancel}
          </button>
          <button
            type="button"
            disabled={saving}
            onclick={handleConfirm}
            class="gpu-press flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-semibold"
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
          class="gpu-press flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-medium"
          style="background: var(--bg-subtle); color: var(--text-primary);"
        >
          <Pencil size={11} />
          <span>{t.aiNewCharEdit}</span>
        </button>
        <button
          type="button"
          disabled={saving}
          onclick={handleConfirm}
          class="gpu-press flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-semibold"
          style="background: var(--accent); color: var(--accent-fg);"
        >
          <Check size={12} />
          <span>{t.aiNewCharAdd}</span>
        </button>
      </div>
    {/if}
  </div>
{/if}
