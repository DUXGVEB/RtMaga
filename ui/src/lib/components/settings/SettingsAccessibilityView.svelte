<script lang="ts">
  import { PanelLeft, PanelRight, RotateCcw, Smartphone } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { viewReveal } from "../../motion";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import type {
    OneHandedMode,
    Settings,
    SettingsSection,
  } from "../../types";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";
  import type { SettingsPatchFn } from "./types";

  interface Props {
    settings: Settings;
    t: FullDictionary;
    resettingSection: SettingsSection | null;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
  }

  let {
    settings: s,
    t,
    resettingSection,
    onPatch,
    onResetSection,
  }: Props = $props();

  const oneHandedOptions: { value: OneHandedMode; label: string }[] = $derived([
    { value: "left", label: t.a11yOneHandedLeft },
    { value: "right", label: t.a11yOneHandedRight },
    { value: "default", label: t.a11yOneHandedDefault },
  ]);
</script>

<div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <SettingGroup id="settings-accessibility" title={t.settingsTabAccessibility}>
    {#snippet headerAction()}
      <button
        type="button"
        onclick={() => onResetSection("accessibility")}
        disabled={resettingSection === "accessibility"}
        class="setting-icon-btn"
        title={t.resetSectionBtn}
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} aria-hidden="true" />
      </button>
    {/snippet}

    {#if deviceEnv.isMobile}
      <SettingRow label={t.a11yOneHandedTitle} layout="responsive">
        <div
          class="inline-grid w-full grid-cols-3 rounded-xl border p-1 sm:w-auto"
          style="border-color: var(--border); background-color: var(--surface-subtle);"
          role="radiogroup"
          aria-label={t.a11yOneHandedTitle}
        >
          {#each oneHandedOptions as opt (opt.value)}
            {@const active = s.accessibility.oneHandedMode === opt.value}
            <button
              type="button"
              role="radio"
              aria-checked={active}
              onclick={() => onPatch((d) => (d.accessibility.oneHandedMode = opt.value))}
              class="seg-btn"
              class:seg-btn-active={active}
            >
              {#if opt.value === "left"}
                <PanelLeft size={13} aria-hidden="true" />
              {:else if opt.value === "right"}
                <PanelRight size={13} aria-hidden="true" />
              {:else}
                <Smartphone size={13} aria-hidden="true" />
              {/if}
              <span class="truncate">{opt.label}</span>
            </button>
          {/each}
        </div>
      </SettingRow>
    {/if}
  </SettingGroup>
</div>

<style>
  .seg-btn {
    display: inline-flex;
    min-height: 2.25rem;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    padding: 0.3rem 0.6rem;
    border: none;
    border-radius: 0.55rem;
    background: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 500;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .seg-btn-active {
    background-color: var(--surface);
    color: var(--text);
    font-weight: 600;
    box-shadow: var(--shadow-sm);
  }

  .setting-icon-btn {
    display: inline-flex;
    width: 2.25rem;
    height: 2.25rem;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 0.6rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text-muted);
    cursor: pointer;
  }

  .setting-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
