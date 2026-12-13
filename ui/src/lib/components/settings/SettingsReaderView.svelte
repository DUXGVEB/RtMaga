<script lang="ts">
  import { ChevronRight, RotateCcw } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { collapseReveal, pressable, viewReveal } from "../../motion";
  import type { DoubleTapAction, ReaderBg, Settings, SettingsSection } from "../../types";
  import ToggleSwitch from "../ToggleSwitch.svelte";
  import SettingAccordion from "./SettingAccordion.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";
  import type { SettingsPatchFn } from "./types";

  interface Props {
    settings: Settings;
    t: FullDictionary;
    resettingSection: SettingsSection | null;
    behaviorOpen?: boolean;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
    onOpenAccessibility: () => void;
  }

  let {
    settings: s,
    t,
    resettingSection,
    behaviorOpen = $bindable(false),
    onPatch,
    onResetSection,
    onOpenAccessibility,
  }: Props = $props();

  const dimEnabled = $derived(s.reader.vertical.dimUnfocused);
  const dimLevel = $derived(s.reader.vertical.dimLevel);
</script>

<div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <SettingGroup id="settings-reader" title={t.readerCatLayout}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("reader")}
        disabled={resettingSection === "reader"}
        class="setting-icon-btn press-spring"
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.noGapModeLabel}>
      <ToggleSwitch
        checked={s.reader.vertical.noGapMode}
        ariaLabel={t.noGapModeLabel}
        onchange={(checked) => {
          onPatch((d) => {
            d.reader.vertical.noGapMode = checked;
            if (!checked && d.reader.vertical.pageGapPx === 0) {
              d.reader.vertical.pageGapPx = 12;
              d.reader.gapPx = 12;
            }
          });
        }}
      />
    </SettingRow>

    {#if !s.reader.vertical.noGapMode}
      <SettingRow label={t.previewGapChip} layout="responsive">
        <div class="flex w-full items-center gap-3 sm:w-52">
          <input
            type="range"
            min="0"
            max="48"
            step="2"
            value={s.reader.vertical.pageGapPx}
            aria-label={t.gapLabel(s.reader.vertical.pageGapPx)}
            oninput={(e) => {
              const v = Number(e.currentTarget.value);
              onPatch((d) => {
                d.reader.vertical.pageGapPx = v;
                d.reader.gapPx = v;
              }, 150);
            }}
            class="min-w-0 flex-1"
          />
          <span class="slider-val">{s.reader.vertical.pageGapPx}px</span>
        </div>
      </SettingRow>
    {/if}

    <SettingRow label={t.previewMarginChip} layout="responsive">
      <div class="flex w-full items-center gap-3 sm:w-52">
        <input
          type="range"
          min="0"
          max="64"
          step="2"
          value={s.reader.behavior.verticalMarginPx}
          aria-label={t.verticalMarginLabel(s.reader.behavior.verticalMarginPx)}
          oninput={(e) => {
            const v = Number(e.currentTarget.value);
            onPatch((d) => (d.reader.behavior.verticalMarginPx = v), 150);
          }}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{s.reader.behavior.verticalMarginPx}px</span>
      </div>
    </SettingRow>

    <SettingRow label={t.autoAppendNext}>
      <ToggleSwitch
        checked={s.reader.autoNextChapter}
        ariaLabel={t.autoAppendNext}
        onchange={(checked) => onPatch((d) => (d.reader.autoNextChapter = checked))}
      />
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-reader-display" title={t.readerCatDisplay}>
    <SettingRow label={t.readerBg} layout="responsive">
      <div class="flex flex-wrap gap-1.5">
        {#each [["dark", t.bgDark], ["light", t.bgLight], ["follow_theme", t.bgAppTheme]] as [val, label] (val)}
          <button
            type="button"
            use:pressable
            onclick={() => onPatch((d) => (d.reader.readerBg = val as ReaderBg))}
            class="setting-chip press-spring"
            class:setting-chip-active={s.reader.readerBg === val}
          >
            {label}
          </button>
        {/each}
      </div>
    </SettingRow>

    <SettingRow label={t.autoWebtoonLabel}>
      <ToggleSwitch
        checked={s.reader.autoWebtoonDetect}
        ariaLabel={t.autoWebtoonLabel}
        onchange={(checked) => onPatch((d) => (d.reader.autoWebtoonDetect = checked))}
      />
    </SettingRow>

    <SettingRow label={t.dimUnfocusedLabel}>
      <ToggleSwitch
        checked={dimEnabled}
        ariaLabel={t.dimUnfocusedLabel}
        onchange={(checked) => onPatch((d) => (d.reader.vertical.dimUnfocused = checked))}
      />

      {#snippet below()}
        {#if dimEnabled}
          <div
            transition:collapseReveal|local
            class="inset-field flex items-center justify-between gap-3 px-3 py-2"
          >
            <span class="text-[12px]" style="color: var(--text-muted);">
              {t.dimLevelLabel(dimLevel)}
            </span>
            <input
              type="range"
              min="0"
              max="100"
              step="5"
              value={dimLevel}
              aria-label={t.dimLevelLabel(dimLevel)}
              oninput={(e) => {
                const v = Number(e.currentTarget.value);
                onPatch((d) => (d.reader.vertical.dimLevel = v), 120);
              }}
              class="w-36 sm:w-48"
            />
          </div>
        {/if}
      {/snippet}
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-reader-controls" title={t.readerCatControls}>
    <SettingRow label={t.doubleTapActionLabel} forId="reader-double-tap" layout="responsive">
      <select
        id="reader-double-tap"
        value={s.reader.behavior.doubleTapAction}
        onchange={(e) => {
          const action = e.currentTarget.value as DoubleTapAction;
          onPatch((d) => (d.reader.behavior.doubleTapAction = action));
        }}
        class="setting-select w-full sm:w-48"
      >
        <option value="zoom">{t.doubleTapZoom}</option>
        <option value="toggle_toolbar">{t.doubleTapToggleToolbar}</option>
        <option value="next_page">{t.doubleTapNextPage}</option>
        <option value="disabled">{t.doubleTapDisabled}</option>
      </select>
    </SettingRow>

    <SettingRow label={t.toolbarAutoHideLabel} forId="toolbar-autohide" layout="responsive">
      <select
        id="toolbar-autohide"
        value={s.reader.behavior.toolbarAutoHideSecs}
        onchange={(e) => {
          const secs = Number(e.currentTarget.value);
          onPatch((d) => (d.reader.behavior.toolbarAutoHideSecs = secs));
        }}
        class="setting-select w-full sm:w-48"
      >
        <option value={0}>{t.toolbarAutoHideOff}</option>
        {#each [2, 3, 5, 8, 12] as sec (sec)}
          <option value={sec}>{t.secondsOption(sec)}</option>
        {/each}
      </select>
    </SettingRow>
  </SettingGroup>

  <SettingAccordion
    id="settings-reader-behavior"
    title={t.readerCatBehavior}
    badge={t.preloadLabel(s.reader.preloadImages)}
    flush={true}
    bind:open={behaviorOpen}
  >
    <SettingRow label={t.keepScreenOnLabel}>
      <ToggleSwitch
        checked={s.reader.behavior.keepScreenOn}
        ariaLabel={t.keepScreenOnLabel}
        onchange={(checked) => onPatch((d) => (d.reader.behavior.keepScreenOn = checked))}
      />
    </SettingRow>

    <SettingRow label={t.autoMarkReadLabel}>
      <ToggleSwitch
        checked={s.reader.behavior.autoMarkReadOnOpen}
        ariaLabel={t.autoMarkReadLabel}
        onchange={(checked) => onPatch((d) => (d.reader.behavior.autoMarkReadOnOpen = checked))}
      />
    </SettingRow>

    <SettingRow label={t.skipBrokenImagesLabel}>
      <ToggleSwitch
        checked={s.reader.behavior.skipBrokenImages}
        ariaLabel={t.skipBrokenImagesLabel}
        onchange={(checked) => onPatch((d) => (d.reader.behavior.skipBrokenImages = checked))}
      />
    </SettingRow>

    <SettingRow label={t.navigationSpeedLabel(s.reader.behavior.navigationSpeed)} layout="responsive">
      <div class="flex w-full items-center gap-3 sm:w-52">
        <input
          type="range"
          min="1"
          max="10"
          step="1"
          value={s.reader.behavior.navigationSpeed}
          aria-label={t.navigationSpeedLabel(s.reader.behavior.navigationSpeed)}
          oninput={(e) => {
            const v = Math.max(1, Math.min(10, Math.round(Number(e.currentTarget.value))));
            onPatch((d) => (d.reader.behavior.navigationSpeed = v), 100);
          }}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{s.reader.behavior.navigationSpeed}</span>
      </div>
    </SettingRow>

    <SettingRow label={t.preloadLabel(s.reader.preloadImages)} layout="responsive">
      <div class="flex w-full items-center gap-3 sm:w-52">
        <input
          type="range"
          min="5"
          max="8"
          step="1"
          value={s.reader.preloadImages}
          aria-label={t.preloadLabel(s.reader.preloadImages)}
          oninput={(e) => {
            const v = Number(e.currentTarget.value);
            onPatch((d) => (d.reader.preloadImages = v), 150);
          }}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{s.reader.preloadImages}</span>
      </div>
    </SettingRow>

    <button
      type="button"
      use:pressable
      onclick={onOpenAccessibility}
      class="press-spring flex w-full items-center justify-between gap-3 px-4 py-3.5 text-left"
    >
      <span class="truncate text-[14px] font-semibold" style="color: var(--text);">
        {t.settingsTabAccessibility}
      </span>
      <ChevronRight size={15} style="color: var(--text-muted);" />
    </button>
  </SettingAccordion>
</div>

<style>
  .setting-chip {
    min-height: 34px;
    padding: 4px 12px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-chip-active {
    border-color: var(--primary-fill);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .setting-select {
    min-height: 40px;
    border-radius: 12px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
    color: var(--text);
    padding: 6px 12px;
    font-size: 13px;
    font-weight: 500;
    outline: none;
  }

  .setting-select:focus {
    border-color: var(--text);
  }

  .slider-val {
    min-width: 40px;
    text-align: right;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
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
