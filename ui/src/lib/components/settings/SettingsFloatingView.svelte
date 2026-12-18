<script lang="ts">
  import {
    Book,
    Bookmark,
    BookOpen,
    Clock,
    Compass,
    Eye,
    EyeOff,
    Globe,
    Home,
    PanelLeft,
    PanelRight,
    RotateCcw,
    Settings as SettingsIcon,
  } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { pressable } from "../../motion";
  import type { FloatingEdge, FloatingScreenKey, Settings, SettingsSection } from "../../types";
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
    placementOpen?: boolean;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
  }

  let {
    settings: s,
    t,
    resettingSection,
    placementOpen = $bindable(false),
    onPatch,
    onResetSection,
  }: Props = $props();

  const floatingScreens: FloatingScreenKey[] = [
    "home",
    "sources",
    "browse",
    "bookmarks",
    "history",
    "manga",
    "reader",
    "settings",
  ];

  const scrollToTopEnabled = $derived(s.floating.scrollToTopScreens.length > 0);
  let savedScrollScreens: FloatingScreenKey[] = [
    "home",
    "sources",
    "browse",
    "bookmarks",
    "history",
    "manga",
    "reader",
    "settings",
  ];

  $effect(() => {
    if (s.floating.scrollToTopScreens.length > 0) {
      savedScrollScreens = [...s.floating.scrollToTopScreens];
    }
  });

  function toggleScrollToTopEnabled() {
    onPatch((d) => {
      if (d.floating.scrollToTopScreens.length > 0) {
        savedScrollScreens = [...d.floating.scrollToTopScreens];
        d.floating.scrollToTopScreens = [];
      } else {
        d.floating.scrollToTopScreens =
          savedScrollScreens.length > 0 ? [...savedScrollScreens] : [...floatingScreens];
      }
    });
  }

  const enabledFloatingCount = $derived(
    (scrollToTopEnabled ? 1 : 0) +
      (s.floating.showReaderSettings ? 1 : 0) +
      (s.floating.showOrientationLock ? 1 : 0)
  );

  function floatingScreenLabel(key: FloatingScreenKey): string {
    switch (key) {
      case "home":
        return t.navHome;
      case "sources":
        return t.navSources;
      case "browse":
        return t.floatingScreenBrowse;
      case "bookmarks":
        return t.navBookmarks;
      case "history":
        return t.navHistory;
      case "manga":
        return t.floatingScreenManga;
      case "reader":
        return t.floatingScreenReader;
      case "settings":
        return t.navSettings;
    }
  }

  function toggleScrollTopScreen(screen: FloatingScreenKey) {
    onPatch((d) => {
      const list = d.floating.scrollToTopScreens;
      if (list.includes(screen)) {
        d.floating.scrollToTopScreens = list.filter((x) => x !== screen);
      } else {
        d.floating.scrollToTopScreens = [...list, screen];
      }
    });
  }
</script>

<div class="flex flex-col gap-5">
  <SettingGroup id="settings-floating" title={t.floatingSection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("floating")}
        disabled={resettingSection === "floating"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.floatingAutoDimLabel}>
      <ToggleSwitch
        checked={s.floating.autoDimInReader}
        ariaLabel={t.floatingAutoDimLabel}
        onchange={(checked) => onPatch((d) => (d.floating.autoDimInReader = checked))}
      />
    </SettingRow>

    <SettingRow label={t.floatingReaderSettingsLabel}>
      <ToggleSwitch
        checked={s.floating.showReaderSettings}
        ariaLabel={t.floatingReaderSettingsLabel}
        onchange={(checked) => onPatch((d) => (d.floating.showReaderSettings = checked))}
      />
    </SettingRow>

    <SettingRow label={t.floatingOrientationLockLabel}>
      <ToggleSwitch
        checked={s.floating.showOrientationLock}
        ariaLabel={t.floatingOrientationLockLabel}
        onchange={(checked) => onPatch((d) => (d.floating.showOrientationLock = checked))}
      />
    </SettingRow>

    <SettingRow label={t.floatingScrollTopScreens} layout="stack">
      <div class="flex flex-wrap gap-1.5">
        {#each floatingScreens as screen (screen)}
          {@const active = s.floating.scrollToTopScreens.includes(screen)}
          <button
            type="button"
            use:pressable
            onclick={() => toggleScrollTopScreen(screen)}
            aria-pressed={active}
            class="setting-chip press-spring inline-flex items-center gap-1.5"
            class:setting-chip-active={active}
          >
            {#if screen === "home"}
              <Home size={12} />
            {:else if screen === "sources"}
              <Globe size={12} />
            {:else if screen === "browse"}
              <Compass size={12} />
            {:else if screen === "bookmarks"}
              <Bookmark size={12} />
            {:else if screen === "history"}
              <Clock size={12} />
            {:else if screen === "manga"}
              <Book size={12} />
            {:else if screen === "reader"}
              <BookOpen size={12} />
            {:else}
              <SettingsIcon size={12} />
            {/if}
            <span>{floatingScreenLabel(screen)}</span>
          </button>
        {/each}
      </div>
    </SettingRow>
  </SettingGroup>

  <SettingAccordion
    id="settings-floating-placement"
    title={t.floatingPositionLabel}
    badge={t.settingsActiveButtonsCount(enabledFloatingCount)}
    flush={true}
    bind:open={placementOpen}
  >
    <SettingRow label={t.floatingScrollTopPos} layout="row">
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          use:pressable
          disabled={!scrollToTopEnabled}
          onclick={() => onPatch((d) => (d.floating.scrollToTop.edge = "left" as FloatingEdge))}
          class="edge-btn press-spring disabled:opacity-40"
          class:edge-btn-active={scrollToTopEnabled && s.floating.scrollToTop.edge === "left"}
          aria-label={t.floatingEdgeLeft}
          title={t.floatingEdgeLeft}
        >
          <PanelLeft size={14} />
        </button>
        <button
          type="button"
          use:pressable
          disabled={!scrollToTopEnabled}
          onclick={() => onPatch((d) => (d.floating.scrollToTop.edge = "right" as FloatingEdge))}
          class="edge-btn press-spring disabled:opacity-40"
          class:edge-btn-active={scrollToTopEnabled && s.floating.scrollToTop.edge === "right"}
          aria-label={t.floatingEdgeRight}
          title={t.floatingEdgeRight}
        >
          <PanelRight size={14} />
        </button>
        <button
          type="button"
          use:pressable
          onclick={toggleScrollToTopEnabled}
          aria-pressed={scrollToTopEnabled}
          aria-label={t.floatingScrollTopPos}
          title={t.floatingScrollTopPos}
          class="edge-btn press-spring"
          class:edge-btn-active={scrollToTopEnabled}
        >
          {#if scrollToTopEnabled}
            <Eye size={14} />
          {:else}
            <EyeOff size={14} />
          {/if}
        </button>
      </div>

      {#snippet below()}
        <CollapsiblePanel open={scrollToTopEnabled}>
          <div class="flex items-center gap-2.5">
            <RangeSlider
              min={15}
              max={88}
              step={1}
              value={s.floating.scrollToTop.verticalPercent}
              ariaLabel={t.floatingScrollTopPos}
              onInput={(v) => onPatch((d) => (d.floating.scrollToTop.verticalPercent = v), 120)}
              class="min-w-0 flex-1"
            />
            <span class="slider-val">{s.floating.scrollToTop.verticalPercent}%</span>
          </div>
        </CollapsiblePanel>
      {/snippet}
    </SettingRow>

    <SettingRow label={t.floatingReaderSettingsLabel} layout="row">
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          use:pressable
          disabled={!s.floating.showReaderSettings}
          onclick={() =>
            onPatch((d) => (d.floating.readerSettings.edge = "left" as FloatingEdge))}
          class="edge-btn press-spring disabled:opacity-40"
          class:edge-btn-active={s.floating.showReaderSettings && s.floating.readerSettings.edge === "left"}
          aria-label={t.floatingEdgeLeft}
          title={t.floatingEdgeLeft}
        >
          <PanelLeft size={14} />
        </button>
        <button
          type="button"
          use:pressable
          disabled={!s.floating.showReaderSettings}
          onclick={() =>
            onPatch((d) => (d.floating.readerSettings.edge = "right" as FloatingEdge))}
          class="edge-btn press-spring disabled:opacity-40"
          class:edge-btn-active={s.floating.showReaderSettings && s.floating.readerSettings.edge === "right"}
          aria-label={t.floatingEdgeRight}
          title={t.floatingEdgeRight}
        >
          <PanelRight size={14} />
        </button>
        <button
          type="button"
          use:pressable
          onclick={() =>
            onPatch((d) => (d.floating.showReaderSettings = !d.floating.showReaderSettings))}
          aria-pressed={s.floating.showReaderSettings}
          aria-label={t.floatingReaderSettingsLabel}
          title={t.floatingReaderSettingsLabel}
          class="edge-btn press-spring"
          class:edge-btn-active={s.floating.showReaderSettings}
        >
          {#if s.floating.showReaderSettings}
            <Eye size={14} />
          {:else}
            <EyeOff size={14} />
          {/if}
        </button>
      </div>

      {#snippet below()}
        <CollapsiblePanel open={s.floating.showReaderSettings}>
          <div class="flex items-center gap-2.5">
            <RangeSlider
              min={15}
              max={88}
              step={1}
              value={s.floating.readerSettings.verticalPercent}
              ariaLabel={t.floatingReaderSettingsLabel}
              onInput={(v) => onPatch((d) => (d.floating.readerSettings.verticalPercent = v), 120)}
              class="min-w-0 flex-1"
            />
            <span class="slider-val">{s.floating.readerSettings.verticalPercent}%</span>
          </div>
        </CollapsiblePanel>
      {/snippet}
    </SettingRow>

    <SettingRow label={t.floatingOrientationLockLabel} layout="row">
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          use:pressable
          disabled={!s.floating.showOrientationLock}
          onclick={() =>
            onPatch((d) => (d.floating.orientationLock.edge = "left" as FloatingEdge))}
          class="edge-btn press-spring disabled:opacity-40"
          class:edge-btn-active={s.floating.showOrientationLock && s.floating.orientationLock.edge === "left"}
          aria-label={t.floatingEdgeLeft}
          title={t.floatingEdgeLeft}
        >
          <PanelLeft size={14} />
        </button>
        <button
          type="button"
          use:pressable
          disabled={!s.floating.showOrientationLock}
          onclick={() =>
            onPatch((d) => (d.floating.orientationLock.edge = "right" as FloatingEdge))}
          class="edge-btn press-spring disabled:opacity-40"
          class:edge-btn-active={s.floating.showOrientationLock && s.floating.orientationLock.edge === "right"}
          aria-label={t.floatingEdgeRight}
          title={t.floatingEdgeRight}
        >
          <PanelRight size={14} />
        </button>
        <button
          type="button"
          use:pressable
          onclick={() =>
            onPatch((d) => (d.floating.showOrientationLock = !d.floating.showOrientationLock))}
          aria-pressed={s.floating.showOrientationLock}
          aria-label={t.floatingOrientationLockLabel}
          title={t.floatingOrientationLockLabel}
          class="edge-btn press-spring"
          class:edge-btn-active={s.floating.showOrientationLock}
        >
          {#if s.floating.showOrientationLock}
            <Eye size={14} />
          {:else}
            <EyeOff size={14} />
          {/if}
        </button>
      </div>

      {#snippet below()}
        <CollapsiblePanel open={s.floating.showOrientationLock}>
          <div class="flex items-center gap-2.5">
            <RangeSlider
              min={15}
              max={88}
              step={1}
              value={s.floating.orientationLock.verticalPercent}
              ariaLabel={t.floatingOrientationLockLabel}
              onInput={(v) => onPatch((d) => (d.floating.orientationLock.verticalPercent = v), 120)}
              class="min-w-0 flex-1"
            />
            <span class="slider-val">{s.floating.orientationLock.verticalPercent}%</span>
          </div>
        </CollapsiblePanel>
      {/snippet}
    </SettingRow>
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
    white-space: nowrap;
    cursor: pointer;
  }

  .setting-chip-active {
    border-color: var(--primary-fill);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .edge-btn {
    display: inline-flex;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    cursor: pointer;
  }

  .edge-btn-active {
    border-color: var(--primary-fill);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .slider-val {
    min-width: 38px;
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
