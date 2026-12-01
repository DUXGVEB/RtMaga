<script lang="ts">
  import {
    Book,
    Bookmark,
    BookOpen,
    Clock,
    Compass,
    Globe,
    Home,
    PanelLeft,
    PanelRight,
    RotateCcw,
    Settings as SettingsIcon,
  } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { viewReveal } from "../../motion";
  import type {
    FloatingEdge,
    FloatingScreenKey,
    Settings,
    SettingsSection,
  } from "../../types";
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

  const enabledFloatingCount = $derived(
    (s.floating.scrollToTopScreens.length > 0 ? 1 : 0) +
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

<div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <SettingGroup id="settings-floating" title={t.floatingSection}>
    {#snippet headerAction()}
      <button
        type="button"
        onclick={() => onResetSection("floating")}
        disabled={resettingSection === "floating"}
        class="setting-icon-btn"
        title={t.resetSectionBtn}
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} aria-hidden="true" />
      </button>
    {/snippet}

    <SettingRow label={t.floatingAutoDimLabel} description={t.floatingAutoDimDesc}>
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
            onclick={() => toggleScrollTopScreen(screen)}
            aria-pressed={active}
            class="setting-chip inline-flex items-center gap-1.5"
            class:setting-chip-active={active}
          >
            {#if screen === "home"}
              <Home size={12} aria-hidden="true" />
            {:else if screen === "sources"}
              <Globe size={12} aria-hidden="true" />
            {:else if screen === "browse"}
              <Compass size={12} aria-hidden="true" />
            {:else if screen === "bookmarks"}
              <Bookmark size={12} aria-hidden="true" />
            {:else if screen === "history"}
              <Clock size={12} aria-hidden="true" />
            {:else if screen === "manga"}
              <Book size={12} aria-hidden="true" />
            {:else if screen === "reader"}
              <BookOpen size={12} aria-hidden="true" />
            {:else}
              <SettingsIcon size={12} aria-hidden="true" />
            {/if}
            <span>{floatingScreenLabel(screen)}</span>
          </button>
        {/each}
      </div>
    </SettingRow>
  </SettingGroup>

  <!-- Progressive Disclosure: Screen-Edge Placement -->
  <SettingAccordion
    id="settings-floating-placement"
    title={t.floatingPositionLabel}
    badge={t.settingsActiveButtonsCount(enabledFloatingCount)}
    flush={true}
    bind:open={placementOpen}
  >
    <SettingRow label={t.floatingScrollTopPos} layout="responsive">
      <div class="flex w-full items-center gap-2 sm:w-auto">
        <button
          type="button"
          onclick={() => onPatch((d) => (d.floating.scrollToTop.edge = "left" as FloatingEdge))}
          class="edge-btn"
          class:edge-btn-active={s.floating.scrollToTop.edge === "left"}
          title={t.floatingEdgeLeft}
          aria-label={t.floatingEdgeLeft}
        >
          <PanelLeft size={14} aria-hidden="true" />
        </button>
        <button
          type="button"
          onclick={() => onPatch((d) => (d.floating.scrollToTop.edge = "right" as FloatingEdge))}
          class="edge-btn"
          class:edge-btn-active={s.floating.scrollToTop.edge === "right"}
          title={t.floatingEdgeRight}
          aria-label={t.floatingEdgeRight}
        >
          <PanelRight size={14} aria-hidden="true" />
        </button>
        <input
          type="range"
          min="15"
          max="88"
          step="1"
          value={s.floating.scrollToTop.verticalPercent}
          aria-label={t.floatingScrollTopPos}
          oninput={(e) => {
            const v = Number(e.currentTarget.value);
            onPatch((d) => (d.floating.scrollToTop.verticalPercent = v), 120);
          }}
          class="min-w-0 flex-1 sm:w-28"
        />
        <span class="slider-val">{s.floating.scrollToTop.verticalPercent}%</span>
      </div>
    </SettingRow>

    {#if s.floating.showReaderSettings}
      <SettingRow label={t.floatingReaderSettingsLabel} layout="responsive">
        <div class="flex w-full items-center gap-2 sm:w-auto">
          <button
            type="button"
            onclick={() =>
              onPatch((d) => (d.floating.readerSettings.edge = "left" as FloatingEdge))}
            class="edge-btn"
            class:edge-btn-active={s.floating.readerSettings.edge === "left"}
            title={t.floatingEdgeLeft}
            aria-label={t.floatingEdgeLeft}
          >
            <PanelLeft size={14} aria-hidden="true" />
          </button>
          <button
            type="button"
            onclick={() =>
              onPatch((d) => (d.floating.readerSettings.edge = "right" as FloatingEdge))}
            class="edge-btn"
            class:edge-btn-active={s.floating.readerSettings.edge === "right"}
            title={t.floatingEdgeRight}
            aria-label={t.floatingEdgeRight}
          >
            <PanelRight size={14} aria-hidden="true" />
          </button>
          <input
            type="range"
            min="15"
            max="88"
            step="1"
            value={s.floating.readerSettings.verticalPercent}
            aria-label={t.floatingReaderSettingsLabel}
            oninput={(e) => {
              const v = Number(e.currentTarget.value);
              onPatch((d) => (d.floating.readerSettings.verticalPercent = v), 120);
            }}
            class="min-w-0 flex-1 sm:w-28"
          />
          <span class="slider-val">{s.floating.readerSettings.verticalPercent}%</span>
        </div>
      </SettingRow>
    {/if}

    {#if s.floating.showOrientationLock}
      <SettingRow label={t.floatingOrientationLockLabel} layout="responsive">
        <div class="flex w-full items-center gap-2 sm:w-auto">
          <button
            type="button"
            onclick={() =>
              onPatch((d) => (d.floating.orientationLock.edge = "left" as FloatingEdge))}
            class="edge-btn"
            class:edge-btn-active={s.floating.orientationLock.edge === "left"}
            title={t.floatingEdgeLeft}
            aria-label={t.floatingEdgeLeft}
          >
            <PanelLeft size={14} aria-hidden="true" />
          </button>
          <button
            type="button"
            onclick={() =>
              onPatch((d) => (d.floating.orientationLock.edge = "right" as FloatingEdge))}
            class="edge-btn"
            class:edge-btn-active={s.floating.orientationLock.edge === "right"}
            title={t.floatingEdgeRight}
            aria-label={t.floatingEdgeRight}
          >
            <PanelRight size={14} aria-hidden="true" />
          </button>
          <input
            type="range"
            min="15"
            max="88"
            step="1"
            value={s.floating.orientationLock.verticalPercent}
            aria-label={t.floatingOrientationLockLabel}
            oninput={(e) => {
              const v = Number(e.currentTarget.value);
              onPatch((d) => (d.floating.orientationLock.verticalPercent = v), 120);
            }}
            class="min-w-0 flex-1 sm:w-28"
          />
          <span class="slider-val">{s.floating.orientationLock.verticalPercent}%</span>
        </div>
      </SettingRow>
    {/if}
  </SettingAccordion>
</div>

<style>
  .setting-chip {
    min-height: 2.1rem;
    padding: 0.3rem 0.7rem;
    border-radius: 0.6rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-chip-active {
    border-color: var(--accent);
    background-color: var(--accent-soft);
    color: var(--accent);
  }

  .edge-btn {
    display: inline-flex;
    width: 2.1rem;
    height: 2.1rem;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 0.55rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text-muted);
    cursor: pointer;
  }

  .edge-btn-active {
    border-color: var(--accent);
    background-color: var(--accent-soft);
    color: var(--accent);
  }

  .slider-val {
    min-width: 2.4rem;
    text-align: right;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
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
