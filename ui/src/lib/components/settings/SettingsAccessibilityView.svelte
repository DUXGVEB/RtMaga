<script lang="ts">
  import { PanelLeft, PanelRight, RotateCcw, Smartphone } from "lucide-svelte";
  import {
    applyBatterySaverMode,
    getPreferredBatterySaverFpsMode,
    isBatterySaverActive,
  } from "../../batterySaver";
  import type { FullDictionary } from "../../i18n";
  import { pressable, springSegmentedPill } from "../../motion";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import type { BatterySaverMode, OneHandedMode, Settings, SettingsSection } from "../../types";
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

  const batterySaverMode = $derived<BatterySaverMode>(s.accessibility.batterySaver ?? "off");
  const batterySaverOn = $derived(isBatterySaverActive(batterySaverMode));
  const batterySaverOptions: { value: BatterySaverMode; label: string }[] = $derived([
    { value: "fps60", label: t.a11yBatterySaverFps60 },
    { value: "fps30", label: t.a11yBatterySaverFps30 },
    { value: "off", label: t.a11yBatterySaverOff },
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

    <SettingRow label={t.a11yBatterySaverTitle} layout="row">
      {#if !batterySaverOn}
        <ToggleSwitch
          checked={false}
          ariaLabel={t.a11yBatterySaverTitle}
          onchange={(checked) => {
            if (checked) {
              applyBatterySaverMode(getPreferredBatterySaverFpsMode(), "manual");
            }
          }}
        />
      {:else}
        <div
          use:springSegmentedPill={batterySaverMode}
          class="inset-field inline-grid grid-cols-3 rounded-[12px] p-1"
          role="radiogroup"
          aria-label={t.a11yBatterySaverTitle}
        >
          {#each batterySaverOptions as opt (opt.value)}
            {@const active = batterySaverMode === opt.value}
            <button
              type="button"
              role="radio"
              aria-checked={active}
              use:pressable
              onclick={() => applyBatterySaverMode(opt.value, "manual")}
              class="seg-btn press-spring min-w-[44px] px-2.5 text-[12px] whitespace-nowrap"
              class:seg-btn-active={active}
            >
              <span>{opt.label}</span>
            </button>
          {/each}
        </div>
      {/if}
      {#snippet below()}
        <p class="text-[11.5px] leading-snug" style="color: var(--text-muted);">
          {t.a11yBatterySaverDesc}
        </p>
      {/snippet}
    </SettingRow>

    <SettingRow label={t.a11yAutoBatterySaverTitle}>
      <ToggleSwitch
        checked={s.accessibility.autoBatterySaver}
        ariaLabel={t.a11yAutoBatterySaverTitle}
        onchange={(checked) => onPatch((d) => (d.accessibility.autoBatterySaver = checked))}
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
