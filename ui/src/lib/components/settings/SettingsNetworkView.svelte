<script lang="ts">
  import { Plus, RotateCcw } from "lucide-svelte";
  import { tick } from "svelte";
  import type { FullDictionary } from "../../i18n";
  import { viewReveal } from "../../motion";
  import type { Settings, SettingsSection } from "../../types";
  import LanSyncPanel from "../LanSyncPanel.svelte";
  import NetworkProtectionPanel from "../NetworkProtectionPanel.svelte";
  import SourceManagerPanel from "../SourceManagerPanel.svelte";
  import ToggleSwitch from "../ToggleSwitch.svelte";
  import SettingAccordion from "./SettingAccordion.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";
  import type { SettingsPatchFn } from "./types";

  interface Props {
    settings: Settings;
    t: FullDictionary;
    resettingSection: SettingsSection | null;
    supplementalOpen?: boolean;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
  }

  let {
    settings: s,
    t,
    resettingSection,
    supplementalOpen = $bindable(false),
    onPatch,
    onResetSection,
  }: Props = $props();

  let sourceManager = $state<SourceManagerPanel | null>(null);

  async function openAddSource() {
    if (!supplementalOpen) {
      supplementalOpen = true;
      await tick();
    }
    sourceManager?.openAddModal();
  }

  const speedPresets: {
    kbps: number;
    labelKey: "unlimited" | "512k" | "1m" | "2m" | "5m" | "10m";
  }[] = [
    { kbps: 0, labelKey: "unlimited" },
    { kbps: 512, labelKey: "512k" },
    { kbps: 1024, labelKey: "1m" },
    { kbps: 2048, labelKey: "2m" },
    { kbps: 5120, labelKey: "5m" },
    { kbps: 10240, labelKey: "10m" },
  ];

  function speedPresetLabel(key: "unlimited" | "512k" | "1m" | "2m" | "5m" | "10m"): string {
    switch (key) {
      case "unlimited":
        return t.speedLimitUnlimited;
      case "512k":
        return "512K";
      case "1m":
        return "1M";
      case "2m":
        return "2M";
      case "5m":
        return "5M";
      case "10m":
        return "10M";
    }
  }
</script>

<div id="settings-network" in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <NetworkProtectionPanel />

  <SettingGroup id="settings-sources" title={t.sourcesSection}>
    {#snippet headerAction()}
      <button
        type="button"
        onclick={() => onResetSection("sources")}
        disabled={resettingSection === "sources"}
        class="setting-icon-btn"
        title={t.resetSectionBtn}
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} aria-hidden="true" />
      </button>
    {/snippet}

    <SettingRow
      label={t.speedLimitLabel}
      forId="settings-speed-limit"
      layout="responsive"
    >
      <div class="flex items-center gap-1.5">
        <input
          id="settings-speed-limit"
          type="number"
          min="0"
          max="102400"
          step="128"
          value={s.sources.speedLimitKbps}
          onchange={(e) => {
            const raw = Math.max(
              0,
              Math.min(102400, Math.round(Number(e.currentTarget.value) || 0))
            );
            onPatch((d) => (d.sources.speedLimitKbps = raw));
          }}
          class="setting-num-input"
        />
        <span class="text-xs" style="color: var(--text-muted);">KB/s</span>
      </div>

      {#snippet below()}
        <div class="flex flex-wrap gap-1.5">
          {#each speedPresets as preset (preset.kbps)}
            <button
              type="button"
              onclick={() => onPatch((d) => (d.sources.speedLimitKbps = preset.kbps))}
              class="setting-chip"
              class:setting-chip-active={s.sources.speedLimitKbps === preset.kbps}
            >
              {speedPresetLabel(preset.labelKey)}
            </button>
          {/each}
        </div>
      {/snippet}
    </SettingRow>

    <SettingRow label={t.headlessLabel}>
      <ToggleSwitch
        checked={s.sources.headlessEnabled}
        ariaLabel={t.headlessLabel}
        onchange={(checked) => onPatch((d) => (d.sources.headlessEnabled = checked))}
      />
    </SettingRow>
  </SettingGroup>

  <LanSyncPanel />

  <SettingAccordion
    id="settings-supplemental-sources"
    title={t.suppSourcesTitle}
    bind:open={supplementalOpen}
  >
    {#snippet headerAction()}
      <button
        type="button"
        onclick={openAddSource}
        class="btn-3d btn-3d-accent inline-flex min-h-[36px] shrink-0 items-center gap-1.5 whitespace-nowrap rounded-xl px-3 py-1.5 text-xs font-semibold"
      >
        <Plus size={14} aria-hidden="true" />
        <span class="whitespace-nowrap">{t.sourcesAddBtn}</span>
      </button>
    {/snippet}
    <SourceManagerPanel bind:this={sourceManager} scope="supplemental" />
  </SettingAccordion>
</div>

<style>
  .setting-num-input {
    width: 5.5rem;
    min-height: 2.15rem;
    border-radius: 0.6rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text);
    padding: 0.35rem 0.6rem;
    text-align: right;
    font-size: 0.8125rem;
    outline: none;
  }

  .setting-num-input:focus {
    border-color: var(--accent);
  }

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

  .setting-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
