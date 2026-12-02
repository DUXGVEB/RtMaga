<script lang="ts">
  import { Download, PanelLeft, PanelRight, RotateCcw, Smartphone } from "lucide-svelte";
  import { onMount } from "svelte";
  import { LANGUAGE_OPTIONS, type FullDictionary } from "../../i18n";
  import { viewReveal } from "../../motion";
  import { aiTranslateStore } from "../../stores/aiTranslate.svelte";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import type {
    Language,
    OneHandedMode,
    Settings,
    SettingsSection,
    TranslationEngine,
  } from "../../types";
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

  onMount(() => {
    void aiTranslateStore.init();
  });

  const oneHandedOptions: { value: OneHandedMode; label: string }[] = $derived([
    { value: "left", label: t.a11yOneHandedLeft },
    { value: "right", label: t.a11yOneHandedRight },
    { value: "default", label: t.a11yOneHandedDefault },
  ]);

  const activeEngine = $derived<TranslationEngine>(
    s.accessibility.translationEngine ?? aiTranslateStore.activeEngine
  );
  const tier2Supported = $derived(aiTranslateStore.tier2Supported);
  const tier2Ready = $derived(aiTranslateStore.tier2Ready);
  const isFallbackToGg = $derived(activeEngine === "ai_local" && !tier2Ready);
  const newCharPromptOn = $derived(s.accessibility.newCharacterPromptEnabled ?? true);

  const runningEngineBadge = $derived(
    isFallbackToGg
      ? t.aiPillGgFallbackBadge
      : activeEngine === "ai_local"
        ? t.aiPillLocalBadge
        : t.aiPillGgBadge
  );

  const translateToggleLabel = $derived(
    activeEngine === "ai_local"
      ? t.a11yLocalAiTranslateToggleTitle
      : t.a11yGgTranslateToggleTitle
  );

  const translateToggleDesc = $derived(
    activeEngine === "gg_translate"
      ? t.a11yTranslationToggleDescGg
      : isFallbackToGg
        ? t.a11yTranslationToggleDescLocalFallback
        : t.a11yTranslationToggleDescLocalReady
  );

  async function selectEngine(engine: TranslationEngine) {
    if (engine === activeEngine) return;
    await aiTranslateStore.setEngine(engine);
  }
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

    <SettingRow
      label={t.a11yTranslationEngineTitle}
      description={t.aiStatusActiveEngine(runningEngineBadge)}
      layout="responsive"
    >
      <div
        class="inline-grid w-full grid-cols-2 gap-1 rounded-xl border p-1 sm:w-auto sm:min-w-[16rem]"
        style="border-color: var(--border); background-color: var(--surface-subtle);"
        role="radiogroup"
        aria-label={t.a11yTranslationEngineTitle}
      >
        <button
          type="button"
          role="radio"
          aria-checked={activeEngine === "gg_translate"}
          onclick={() => void selectEngine("gg_translate")}
          class="engine-seg-btn"
          class:engine-seg-btn-active={activeEngine === "gg_translate"}
        >
          <span class="truncate font-semibold">{t.aiEngineGgLabel}</span>
          <span class="truncate text-[10px] opacity-75">{t.aiEngineGgDesc}</span>
        </button>

        <button
          type="button"
          role="radio"
          aria-checked={activeEngine === "ai_local"}
          disabled={!tier2Supported}
          onclick={() => void selectEngine("ai_local")}
          class="engine-seg-btn disabled:opacity-45"
          class:engine-seg-btn-active={activeEngine === "ai_local"}
        >
          <span class="inline-flex items-center gap-1 truncate font-semibold">
            <span>{t.aiEngineLocalLabel}</span>
            {#if !tier2Ready && tier2Supported}
              <Download size={10} style="color: var(--accent);" aria-hidden="true" />
            {/if}
          </span>
          <span class="truncate text-[10px] opacity-75">{t.aiEngineLocalDesc}</span>
        </button>
      </div>
    </SettingRow>

    <SettingRow label={translateToggleLabel} description={translateToggleDesc}>
      <ToggleSwitch
        checked={s.accessibility.aiTranslationOverlay}
        ariaLabel={translateToggleLabel}
        onchange={(checked) => void aiTranslateStore.requestToggleTranslation(checked)}
      />
    </SettingRow>

    <SettingRow label={t.a11yBubbleZoomTitle}>
      <ToggleSwitch
        checked={s.accessibility.bubbleAutoZoom}
        ariaLabel={t.a11yBubbleZoomTitle}
        onchange={(checked) => void aiTranslateStore.requestToggleBubbleZoom(checked)}
      />
    </SettingRow>

    <SettingRow label={t.aiNewCharPromptToggle}>
      <ToggleSwitch
        checked={newCharPromptOn}
        ariaLabel={t.aiNewCharPromptToggle}
        onchange={(checked) =>
          onPatch((d) => {
            d.accessibility.newCharacterPromptEnabled = checked;
          })}
      />
    </SettingRow>

    <SettingRow label={t.a11yTargetLangTitle} forId="a11y-target-lang" layout="responsive">
      <select
        id="a11y-target-lang"
        value={s.accessibility.translationTargetLang ?? ""}
        onchange={(e) => {
          const val = (e.currentTarget as HTMLSelectElement).value;
          void aiTranslateStore.setTargetLanguage(val ? (val as Language) : null);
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

  .engine-seg-btn {
    display: flex;
    min-height: 2.75rem;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.1rem;
    padding: 0.35rem 0.65rem;
    border: 1px solid transparent;
    border-radius: 0.6rem;
    background: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    line-height: 1.2;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .engine-seg-btn-active {
    background-color: var(--surface);
    border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
    color: var(--text);
    box-shadow: var(--shadow-sm);
  }

  .setting-select {
    min-height: 2.35rem;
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

  .setting-icon-btn:hover:not(:disabled) {
    color: var(--text);
    background-color: var(--surface-hover);
  }

  .setting-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
