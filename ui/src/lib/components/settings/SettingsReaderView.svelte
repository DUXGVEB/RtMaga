<script lang="ts">
  import { ChevronRight, Monitor, Moon, RotateCcw, Sun } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { edgeScrollEnabled, scrollSpeed } from "../../edgeScroll";
  import { pressable, springSegmentedPill } from "../../motion";
  import type { DoubleTapAction, ReaderBg, Settings, SettingsSection } from "../../types";
  import CollapsiblePanel from "../CollapsiblePanel.svelte";
  import RangeSlider from "../RangeSlider.svelte";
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

<div class="flex flex-col gap-5">
  <SettingGroup id="settings-reader" title={t.readerCatLayout}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("reader")}
        disabled={resettingSection === "reader"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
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

    <CollapsiblePanel
      open={!s.reader.vertical.noGapMode}
      contentClass="border-t"
      contentStyle="border-color: var(--divider);"
    >
      <SettingRow label={t.previewGapChip} layout="row">
        <div class="flex w-[136px] items-center gap-2.5 sm:w-48">
          <RangeSlider
            min={0}
            max={48}
            step={2}
            value={s.reader.vertical.pageGapPx}
            ariaLabel={t.gapLabel(s.reader.vertical.pageGapPx)}
            onInput={(v) => {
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
    </CollapsiblePanel>

    <SettingRow label={t.previewMarginChip} layout="row">
      <div class="flex w-[136px] items-center gap-2.5 sm:w-48">
        <RangeSlider
          min={0}
          max={64}
          step={2}
          value={s.reader.behavior.verticalMarginPx}
          ariaLabel={t.verticalMarginLabel(s.reader.behavior.verticalMarginPx)}
          onInput={(v) => {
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

    <SettingRow label={t.edgeScrollLabel}>
      <ToggleSwitch
        checked={$edgeScrollEnabled}
        ariaLabel={t.edgeScrollLabel}
        onchange={(checked) => edgeScrollEnabled.set(checked)}
      />
    </SettingRow>

    <CollapsiblePanel
      open={$edgeScrollEnabled}
      contentClass="border-t"
      contentStyle="border-color: var(--divider);"
    >
      <SettingRow label={t.edgeScrollSpeedLabel} layout="row">
        <div class="flex w-[136px] items-center gap-2.5 sm:w-48">
          <RangeSlider
            min={20}
            max={600}
            step={10}
            value={$scrollSpeed}
            ariaLabel={t.edgeScrollSpeedLabel}
            onInput={(v) => scrollSpeed.set(v)}
            class="min-w-0 flex-1"
          />
          <span class="slider-val">{$scrollSpeed}</span>
        </div>
      </SettingRow>
    </CollapsiblePanel>
  </SettingGroup>

  <SettingGroup id="settings-reader-display" title={t.readerCatDisplay}>
    <SettingRow label={t.readerBg} layout="row">
      <div
        use:springSegmentedPill={s.reader.readerBg}
        class="inset-field inline-grid grid-cols-3 rounded-[12px] p-1"
        role="radiogroup"
        aria-label={t.readerBg}
      >
        {#each [["dark", t.bgDark], ["light", t.bgLight], ["follow_theme", t.bgAppTheme]] as [val, label] (val)}
          {@const active = s.reader.readerBg === val}
          <button
            type="button"
            role="radio"
            aria-checked={active}
            aria-label={label}
            title={label}
            use:pressable
            onclick={() => onPatch((d) => (d.reader.readerBg = val as ReaderBg))}
            class="seg-btn seg-btn-icon press-spring"
            class:seg-btn-active={active}
          >
            {#if val === "dark"}
              <Moon size={15} aria-hidden="true" />
            {:else if val === "light"}
              <Sun size={15} aria-hidden="true" />
            {:else}
              <Monitor size={15} aria-hidden="true" />
            {/if}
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
        <CollapsiblePanel open={dimEnabled}>
          <div class="inset-field flex items-center gap-3 px-3 py-2">
            <RangeSlider
              min={0}
              max={100}
              step={5}
              value={dimLevel}
              ariaLabel={t.dimLevelLabel(dimLevel)}
              onInput={(v) => onPatch((d) => (d.reader.vertical.dimLevel = v), 120)}
              class="min-w-0 flex-1"
            />
            <span class="slider-val">{dimLevel}%</span>
          </div>
        </CollapsiblePanel>
      {/snippet}
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-reader-controls" title={t.readerCatControls}>
    <SettingRow label={t.doubleTapActionLabel} forId="reader-double-tap" layout="row">
      <select
        id="reader-double-tap"
        value={s.reader.behavior.doubleTapAction}
        onchange={(e) => {
          const action = e.currentTarget.value as DoubleTapAction;
          onPatch((d) => (d.reader.behavior.doubleTapAction = action));
        }}
        class="setting-select w-auto max-w-[165px]"
      >
        <option value="zoom">{t.doubleTapZoom}</option>
        <option value="toggle_toolbar">{t.doubleTapToggleToolbar}</option>
        <option value="next_page">{t.doubleTapNextPage}</option>
        <option value="disabled">{t.doubleTapDisabled}</option>
      </select>
    </SettingRow>

    <SettingRow label={t.toolbarAutoHideLabel} forId="toolbar-autohide" layout="row">
      <select
        id="toolbar-autohide"
        value={s.reader.behavior.toolbarAutoHideSecs}
        onchange={(e) => {
          const secs = Number(e.currentTarget.value);
          onPatch((d) => (d.reader.behavior.toolbarAutoHideSecs = secs));
        }}
        class="setting-select w-auto max-w-[165px]"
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

    <SettingRow label={t.navigationSpeedLabel(s.reader.behavior.navigationSpeed)} layout="row">
      <div class="flex w-[128px] items-center gap-2.5 sm:w-48">
        <RangeSlider
          min={1}
          max={10}
          step={1}
          value={s.reader.behavior.navigationSpeed}
          ariaLabel={t.navigationSpeedLabel(s.reader.behavior.navigationSpeed)}
          onInput={(v) => {
            const clamped = Math.max(1, Math.min(10, Math.round(v)));
            onPatch((d) => (d.reader.behavior.navigationSpeed = clamped), 100);
          }}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{s.reader.behavior.navigationSpeed}</span>
      </div>
    </SettingRow>

    <SettingRow label={t.preloadLabel(s.reader.preloadImages)} layout="row">
      <div class="flex w-[128px] items-center gap-2.5 sm:w-48">
        <RangeSlider
          min={5}
          max={8}
          step={1}
          value={s.reader.preloadImages}
          ariaLabel={t.preloadLabel(s.reader.preloadImages)}
          onInput={(v) => onPatch((d) => (d.reader.preloadImages = v), 150)}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{s.reader.preloadImages}</span>
      </div>
    </SettingRow>

    <button
      type="button"
      use:pressable
      onclick={onOpenAccessibility}
      class="press-spring press-row flex w-full items-center justify-between gap-3 px-4 py-3.5 text-left"
    >
      <span class="truncate text-[14px] font-semibold" style="color: var(--text);">
        {t.settingsTabAccessibility}
      </span>
      <ChevronRight size={15} style="color: var(--text-muted);" />
    </button>
  </SettingAccordion>
</div>

<style>
  .seg-btn {
    display: inline-flex;
    min-height: 34px;
    align-items: center;
    justify-content: center;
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
