<script lang="ts">
  import { PanelLeft, PanelRight, RotateCcw, Smartphone } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { pressable, springSegmentedPill } from "../../motion";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import type { OneHandedMode, Settings, SettingsSection } from "../../types";
  import ToggleSwitch from "../ToggleSwitch.svelte";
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
</script><div class="flex flex-col gap-5">
  <SettingGroup id="settings-accessibility" title={t.settingsTabAccessibility}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("accessibility")}
        disabled={resettingSection === "accessibility"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    {#if deviceEnv.isMobile}
      <SettingRow label={t.a11yOneHandedTitle} layout="row">
        <div
          use:springSegmentedPill={s.accessibility.oneHandedMode}
          class="inset-field inline-grid grid-cols-3 rounded-[12px] p-1"
          role="radiogroup"
          aria-label={t.a11yOneHandedTitle}
        >
          {#each oneHandedOptions as opt (opt.value)}
            {@const active = s.accessibility.oneHandedMode === opt.value}
            <button
              type="button"
              role="radio"
              aria-checked={active}
              aria-label={opt.label}
              title={opt.label}
              use:pressable
              onclick={() => onPatch((d) => (d.accessibility.oneHandedMode = opt.value))}
              class="seg-btn seg-btn-icon press-spring"
              class:seg-btn-active={active}
            >
              {#if opt.value === "left"}
                <PanelLeft size={15} aria-hidden="true" />
              {:else if opt.value === "right"}
                <PanelRight size={15} aria-hidden="true" />
              {:else}
                <Smartphone size={15} aria-hidden="true" />
              {/if}
            </button>
          {/each}
        </div>
      </SettingRow>
    {/if}

    <SettingRow label={t.a11yReduceMotionTitle}>
      <ToggleSwitch
        checked={s.accessibility.reduceMotion}
        ariaLabel={t.a11yReduceMotionTitle}
        onchange={(checked) => onPatch((d) => (d.accessibility.reduceMotion = checked))}
      />
    </SettingRow>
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

  .seg-btn-icon {
    width: 36px;
    min-height: 32px;
    padding: 0;
  }

  .seg-btn-active {
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .setting-btn {
    display: inline-flex;
    min-height: 32px;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--chip-bg);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-btn:disabled {
    opacity: 0.45;
    cursor: default;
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
