<script lang="ts">
  import { PanelLeft, PanelRight, RotateCcw, Smartphone } from "lucide-svelte";
  import { LANGUAGE_OPTIONS, type FullDictionary } from "../../i18n";
  import { viewReveal } from "../../motion";
  import { aiTranslateStore } from "../../stores/aiTranslate.svelte";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import type { Language, OneHandedMode, Settings, SettingsSection } from "../../types";
  import ToggleSwitch from "../ToggleSwitch.svelte";
  import TranslationModelPanel from "../TranslationModelPanel.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";
  import type { SettingsPatchFn } from "./types";

  interface Props {
    settings: Settings;
    t: FullDictionary;
    activeLanguageLabel: string;
    resettingSection: SettingsSection | null;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
  }

  let {
    settings: s,
    t,
    activeLanguageLabel,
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

    <SettingRow label={t.a11yBubbleZoomTitle}>
      <ToggleSwitch
        checked={s.accessibility.bubbleAutoZoom}
        ariaLabel={t.a11yBubbleZoomTitle}
        onchange={(checked) => aiTranslateStore.requestToggleBubbleZoom(checked)}
      />
    </SettingRow>

    <SettingRow label={t.a11yAiTranslateTitle}>
      <ToggleSwitch
        checked={s.accessibility.aiTranslationOverlay}
        ariaLabel={t.a11yAiTranslateTitle}
        onchange={(checked) => aiTranslateStore.requestToggleTranslation(checked)}
      />
    </SettingRow>

    <SettingRow label={t.a11yTargetLangTitle} forId="a11y-target-lang" layout="responsive">
      <select
        id="a11y-target-lang"
        value={s.accessibility.translationTargetLang ?? ""}
        onchange={(e) => {
          const val = (e.currentTarget as HTMLSelectElement).value;
          aiTranslateStore.setTargetLanguage(val ? (val as Language) : null);
        }}
        class="setting-select w-full sm:w-52"
      >
        <option value="">{t.a11yTargetLangAuto} ({activeLanguageLabel})</option>
        {#each LANGUAGE_OPTIONS as opt (opt.code)}
          <option value={opt.code}>{opt.label}</option>
        {/each}
      </select>
    </SettingRow>
  </SettingGroup>

  <TranslationModelPanel />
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
  }

  .seg-btn-active {
    background-color: var(--surface);
    color: var(--text);
    font-weight: 600;
    box-shadow: var(--shadow-sm);
  }

  .setting-select {
    min-height: 2.25rem;
    border-radius: 0.65rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text);
    padding: 0.4rem 0.7rem;
    font-size: 0.8125rem;
    outline: none;
  }

  .setting-select:focus {
    border-color: var(--accent);
  }

  .setting-icon-btn {
    display: inline-flex;
    width: 2.1rem;
    height: 2.1rem;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 0.6rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text-muted);
    cursor: pointer;
  }

  .setting-icon-btn:hover:not(:disabled) {
    color: var(--text);
    background-color: var(--surface-hover);
  }

  .setting-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
