<script lang="ts">
  import { Check, RotateCcw, Save } from "lucide-svelte";
  import { untrack } from "svelte";
  import {
    canCommitRollerDraft,
    clampEngineLevel,
    commitRollerDraft,
    createRollerGesture,
    formatEngineLevel,
    rollerPointerDown,
    rollerPointerMove,
    rollerPointerUp,
  } from "../engineTuneModel";

  interface Props {
    label: string;
    undoLabel: string;
    saveLabel?: string;
    savedLabel?: string;
    confirmLevelAria?: string;
    level: number;
    canUndo: boolean;
    isPinned?: boolean;
    onProposeLevel: (nextLevel: number) => void;
    onUndo: () => void;
    onSave?: () => void;
  }

  let {
    label,
    undoLabel,
    saveLabel = "Save",
    savedLabel = "Saved",
    confirmLevelAria = "Apply level",
    level,
    canUndo,
    isPinned = false,
    onProposeLevel,
    onUndo,
    onSave,
  }: Props = $props();

  let draftLevel = $state(untrack(() => clampEngineLevel(level)));
  let gesture = $state(untrack(() => createRollerGesture(level)));
  let activePointerId = $state<number | null>(null);

  $effect(() => {
    const synced = clampEngineLevel(level);
    draftLevel = synced;
    gesture = createRollerGesture(synced);
    activePointerId = null;
  });

  const displayedLevel = $derived(gesture.pointerActive ? gesture.draftLevel : draftLevel);
  const canConfirmDraft = $derived(canCommitRollerDraft(level, displayedLevel));

  function handleConfirmLevel(ev: MouseEvent) {
    ev.stopPropagation();
    const res = commitRollerDraft(level, displayedLevel);
    if (res.shouldConfirm) {
      onProposeLevel(res.proposedLevel);
    }
  }

  function handlePointerDown(ev: PointerEvent) {
    ev.stopPropagation();
    activePointerId = ev.pointerId;
    const el = ev.currentTarget as HTMLElement | null;
    try {
      el?.setPointerCapture(ev.pointerId);
    } catch {}
    gesture = rollerPointerDown(gesture, ev.clientY, performance.now(), draftLevel);
  }

  function handlePointerMove(ev: PointerEvent) {
    if (!gesture.pointerActive || activePointerId !== ev.pointerId) return;
    ev.stopPropagation();
    gesture = rollerPointerMove(gesture, ev.clientY, performance.now());
  }

  function handlePointerUp(ev: PointerEvent) {
    if (!gesture.pointerActive || activePointerId !== ev.pointerId) return;
    ev.stopPropagation();
    activePointerId = null;
    const res = rollerPointerUp(gesture);
    gesture = res.nextState;
    if (res.changed) {
      draftLevel = res.proposedLevel;
    }
  }
</script><div
  class="flex w-full items-center justify-between gap-2 px-4 py-2"
  role="group"
  aria-label={label}
>
  <div class="flex min-w-0 flex-1 flex-col gap-1.5">
    <span class="truncate text-[13.5px] font-medium" style="color: var(--text);">
      {label}
    </span>
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        disabled={!canUndo}
        onclick={(e) => {
          e.stopPropagation();
          if (canUndo) onUndo();
        }}
        class="inline-flex w-fit items-center gap-1 rounded-[8px] px-2 py-0.5 text-[11px] font-semibold transition-opacity disabled:opacity-35"
        style="background-color: var(--chip-bg); color: var(--text);"
      >
        <RotateCcw size={11} strokeWidth={2.2} />
        <span>{undoLabel}</span>
      </button>

      {#if onSave}
        <button
          type="button"
          onclick={(e) => {
            e.stopPropagation();
            onSave();
          }}
          aria-pressed={isPinned}
          class="inline-flex w-fit items-center gap-1 rounded-[8px] px-2 py-0.5 text-[11px] font-semibold transition-opacity"
          style={isPinned
            ? "background-color: var(--primary-fill); color: var(--primary-fg);"
            : "background-color: var(--chip-bg); color: var(--text);"}
        >
          <Save size={11} strokeWidth={2.2} />
          <span>{isPinned ? savedLabel : saveLabel}</span>
        </button>
      {/if}
    </div>
  </div>

  <div class="flex shrink-0 items-center gap-1.5">
    <div
      role="slider"
      tabindex="0"
      aria-label={label}
      aria-valuemin={-40}
      aria-valuemax={40}
      aria-valuenow={displayedLevel}
      onpointerdown={handlePointerDown}
      onpointermove={handlePointerMove}
      onpointerup={handlePointerUp}
      onpointercancel={handlePointerUp}
      class="flex h-12 w-12 shrink-0 flex-col items-center justify-center rounded-[12px] select-none"
      style="touch-action: none; background-color: var(--surface-inset); border: 1px solid {gesture.unlocked || canConfirmDraft ? 'var(--primary-fill)' : 'var(--border)'}; color: var(--text);"
    >
      <span class="text-[9px] leading-none opacity-45">▲</span>
      <span class="my-0.5 text-[13px] font-bold tabular-nums leading-none">
        {formatEngineLevel(displayedLevel)}
      </span>
      <span class="text-[9px] leading-none opacity-45">▼</span>
    </div>

    <button
      type="button"
      disabled={!canConfirmDraft}
      onclick={handleConfirmLevel}
      aria-label={confirmLevelAria}
      class="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px] transition-opacity disabled:opacity-30"
      style={canConfirmDraft
        ? "background-color: var(--primary-fill); color: var(--primary-fg);"
        : "background-color: var(--surface-inset); border: 1px solid var(--border); color: var(--text-muted);"}
    >
      <Check size={16} strokeWidth={2.5} />
    </button>
  </div>
</div>
