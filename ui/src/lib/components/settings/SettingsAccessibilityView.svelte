<script lang="ts">
  import { PanelLeft, PanelRight, RotateCcw, Smartphone } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { pressable, viewReveal } from "../../motion";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import type { OneHandedMode, Settings, SettingsSection } from "../../types";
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

  let { settings: s, t, resettingSection, onPatch, onResetSection }: Props = $props();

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
        use:pressable
        onclick={() => onResetSection("accessibility")}
        disabled={resettingSection === "accessibility"}
        class="setting-icon-btn press-spring"
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    {#if deviceEnv.isMobile}
      <SettingRow label={t.a11yOneHandedTitle} layout="responsive">
        <div
          class="inset-field inline-grid w-full grid-cols-3 rounded-[12px] p-1 sm:w-auto"
          role="radiogroup"
          aria-label={t.a11yOneHandedTitle}
        >
          {#each oneHandedOptions as opt (opt.value)}
            {@const active = s.accessibility.oneHandedMode === opt.value}
            <button
              type="button"
              role="radio"
              aria-checked={active}
              use:pressable
              onclick={() => onPatch((d) => (d.accessibility.oneHandedMode = opt.value))}
              class="seg-btn press-spring"
              class:seg-btn-active={active}
            >
              {#if opt.value === "left"}
                <PanelLeft size={13} />
              {:else if opt.value === "right"}
                <PanelRight size={13} />
              {:else}
                <Smartphone size={13} />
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
    min-height: 36px;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 4px 10px;
    border: none;
    border-radius: 9px;
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .seg-btn-active {
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .setting-icon-btn {
    display: inline-flex;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--chip-bg);
    color: var(--text);
    cursor: pointer;
  }

  .setting-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
