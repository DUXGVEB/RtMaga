<script lang="ts">
  import { LogOut, Plus, RotateCcw, Trash2 } from "lucide-svelte";
  import { onMount, tick } from "svelte";
  import { api } from "../../api";
  import { getLocale, type FullDictionary } from "../../i18n";
  import { pressable } from "../../motion";
  import { fetchFailureStore } from "../../stores/fetchFailure.svelte";
  import { toasts } from "../../stores/toast.svelte";
  import type { HostAuthSessionSummary, Settings, SettingsSection } from "../../types";
  import NetworkProtectionPanel from "../NetworkProtectionPanel.svelte";
  import RangeSlider from "../RangeSlider.svelte";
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
  let loginSessions = $state<HostAuthSessionSummary[]>([]);
  let loginBusyDomain = $state<string | null>(null);
  let clearingAllLogins = $state(false);

  async function refreshLoginSessions() {
    try {
      loginSessions = await api.listHostLoginSessions();
    } catch {
      loginSessions = [];
    }
  }

  onMount(() => {
    void refreshLoginSessions();
  });

  function formatSessionTime(ts: number): string {
    if (!ts) return "";
    try {
      return new Date(ts * 1000).toLocaleString(getLocale(s.language), {
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch {
      return "";
    }
  }

  async function logoutDomain(domain: string) {
    if (loginBusyDomain || clearingAllLogins) return;
    loginBusyDomain = domain;
    try {
      loginSessions = await api.logoutHostLoginSession(domain);
      fetchFailureStore.clearLoginAttempt("", domain);
      toasts.push(t.loginSessionLoggedOutToast(domain), "info", 2400);
    } catch {
      toasts.push(t.loginSessionClearFailedToast, "error", 2800);
    } finally {
      loginBusyDomain = null;
    }
  }

  async function clearAllLogins() {
    if (loginBusyDomain || clearingAllLogins || loginSessions.length === 0) return;
    clearingAllLogins = true;
    try {
      const prev = [...loginSessions];
      loginSessions = await api.clearAllHostLoginSessions();
      for (const item of prev) {
        fetchFailureStore.clearLoginAttempt("", item.domain);
      }
      toasts.push(t.loginSessionClearedAllToast, "info", 2400);
    } catch {
      toasts.push(t.loginSessionClearFailedToast, "error", 2800);
    } finally {
      clearingAllLogins = false;
    }
  }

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
</script><div id="settings-network" class="flex flex-col gap-5">
  <NetworkProtectionPanel />

  <SettingGroup id="settings-sources" title={t.sourcesSection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("sources")}
        disabled={resettingSection === "sources"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.speedLimitLabel} forId="settings-speed-limit" layout="row">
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
        <span class="text-[12px]" style="color: var(--text-muted);">KB/s</span>
      </div>

      {#snippet below()}
        <div class="grid grid-cols-3 gap-1.5">
          {#each speedPresets as preset (preset.kbps)}
            <button
              type="button"
              use:pressable
              onclick={() => onPatch((d) => (d.sources.speedLimitKbps = preset.kbps))}
              class="setting-chip press-spring text-center"
              class:setting-chip-active={s.sources.speedLimitKbps === preset.kbps}
            >
              {speedPresetLabel(preset.labelKey)}
            </button>
          {/each}
        </div>
      {/snippet}
    </SettingRow>

    <SettingRow label={t.maxConnPerHostLabel(s.sources.maxConnPerHost)} layout="stack">
      <div class="flex w-full items-center gap-3">
        <span class="text-[11px]" style="color: var(--text-muted);">1</span>
        <RangeSlider
          min={1}
          max={8}
          step={1}
          value={s.sources.maxConnPerHost}
          ariaLabel={t.maxConnPerHostLabel(s.sources.maxConnPerHost)}
          onInput={(v) => onPatch((d) => (d.sources.maxConnPerHost = v), 150)}
          class="min-w-0 flex-1"
        />
        <span class="text-[11px]" style="color: var(--text-muted);">8</span>
      </div>
    </SettingRow>

    <SettingRow label={t.headlessLabel}>
      <ToggleSwitch
        checked={s.sources.headlessEnabled}
        ariaLabel={t.headlessLabel}
        onchange={(checked) => onPatch((d) => (d.sources.headlessEnabled = checked))}
      />
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-login-sessions" title={t.loginSessionsSection}>
    {#snippet headerAction()}
      {#if loginSessions.length > 0}
        <button
          type="button"
          use:pressable
          onclick={() => void clearAllLogins()}
          disabled={clearingAllLogins || loginBusyDomain !== null}
          class="setting-btn press-spring"
        >
          <Trash2 size={13} />
          <span>{t.loginSessionClearAllBtn}</span>
        </button>
      {/if}
    {/snippet}

    {#if loginSessions.length === 0}
      <p class="px-1 py-1 text-[12.5px]" style="color: var(--text-muted);">
        {t.loginSessionsEmpty}
      </p>
    {:else}
      <div class="flex flex-col gap-2">
        {#each loginSessions as item (item.domain)}
          <div
            class="flex items-center justify-between gap-3 rounded-[12px] px-3 py-2"
            style="background-color: var(--surface-inset); border: 1px solid var(--border);"
          >
            <div class="min-w-0 flex-1">
              <div class="truncate text-[13px] font-semibold" style="color: var(--text);">
                {item.domain}
              </div>
              {#if item.updatedAt > 0}
                <div class="text-[11px]" style="color: var(--text-muted);">
                  {t.loginSessionSavedAt(formatSessionTime(item.updatedAt))}
                </div>
              {/if}
            </div>
            <button
              type="button"
              use:pressable
              onclick={() => void logoutDomain(item.domain)}
              disabled={clearingAllLogins || loginBusyDomain === item.domain}
              class="setting-btn press-spring shrink-0"
            >
              <LogOut size={13} />
              <span>{t.loginSessionLogoutBtn}</span>
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </SettingGroup>

  <SettingAccordion
    id="settings-supplemental-sources"
    title={t.suppSourcesTitle}
    bind:open={supplementalOpen}
  >
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={openAddSource}
        class="btn-primary press-spring h-8 shrink-0 rounded-[10px] px-3 text-[12px]"
      >
        <Plus size={13} />
        <span>{t.sourcesAddBtn}</span>
      </button>
    {/snippet}
    <SourceManagerPanel bind:this={sourceManager} scope="supplemental" />
  </SettingAccordion>
</div>
<style>
  .setting-num-input {
    width: 88px;
    min-height: 36px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
    color: var(--text);
    padding: 4px 10px;
    text-align: right;
    font-size: 13px;
    outline: none;
  }

  .setting-num-input:focus {
    border-color: var(--text);
  }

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
