<script lang="ts">
  import {
    AlertCircle,
    AlertTriangle,
    ArrowDown,
    ArrowUp,
    Bell,
    Bookmark,
    Check,
    CheckCircle2,
    Clock,
    Compass,
    Download,
    Home,
    Loader2,
    Monitor,
    Moon,
    RefreshCw,
    RotateCcw,
    Settings as SettingsIcon,
    Sparkles,
    Sun,
    X,
  } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { LANGUAGE_OPTIONS, type FullDictionary } from "../../i18n";
  import { badgePop, collapseReveal, flipDuration, viewReveal } from "../../motion";
  import { appReleaseStore } from "../../stores/appRelease.svelte";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import { readingNotificationStore } from "../../stores/readingNotification.svelte";
  import { settingsStore } from "../../stores/settings.svelte";
  import { updatesStore } from "../../stores/updates.svelte";
  import {
    computeAccentTokens,
    DARK_ACCENT_PRESETS,
    DEFAULT_DARK_ACCENT,
    DEFAULT_LIGHT_ACCENT,
    DEFAULT_NAV_ORDER,
    LIGHT_ACCENT_PRESETS,
    moveNavDestination,
    normalizeHexColor,
    normalizeNavOrder,
  } from "../../themeAccent";
  import type {
    Language,
    NavDestination,
    NotificationPermissionInfo,
    ReadingNotificationPrivacyMode,
    Settings,
    SettingsSection,
    Theme,
  } from "../../types";
  import ToggleSwitch from "../ToggleSwitch.svelte";
  import SettingAccordion from "./SettingAccordion.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";
  import type { SettingsPatchFn } from "./types";

  interface Props {
    settings: Settings;
    t: FullDictionary;
    notifPerm: NotificationPermissionInfo;
    resettingSection: SettingsSection | null;
    accentOpen?: boolean;
    navOrderOpen?: boolean;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
    onRequestNotifPermission: () => void;
  }

  let {
    settings: s,
    t,
    notifPerm,
    resettingSection,
    accentOpen = $bindable(false),
    navOrderOpen = $bindable(false),
    onPatch,
    onResetSection,
    onRequestNotifPermission,
  }: Props = $props();

  let editingAccentMode = $state<"light" | "dark">(settingsStore.resolvedTheme);
  let lastSyncedTheme = $state(settingsStore.resolvedTheme);
  $effect(() => {
    const resolved = settingsStore.resolvedTheme;
    if (resolved !== lastSyncedTheme) {
      lastSyncedTheme = resolved;
      editingAccentMode = resolved;
    }
  });

  const navOrder = $derived(normalizeNavOrder(s.ui.navOrder));
  const isDefaultNavOrder = $derived(navOrder.every((d, i) => d === DEFAULT_NAV_ORDER[i]));
  const editedAccentHex = $derived(
    editingAccentMode === "dark" ? s.ui.darkAccent : s.ui.lightAccent
  );
  const editedAccentPresets = $derived(
    editingAccentMode === "dark" ? DARK_ACCENT_PRESETS : LIGHT_ACCENT_PRESETS
  );
  const editedAccentContrast = $derived(
    computeAccentTokens(editedAccentHex, editingAccentMode).surfaceContrast
  );
  const activeAccentHex = $derived(
    settingsStore.resolvedTheme === "dark" ? s.ui.darkAccent : s.ui.lightAccent
  );

  const deviceDetectedSub = $derived(
    deviceEnv.info.skin && deviceEnv.info.skin !== "desktop"
      ? `${deviceEnv.info.realDeviceName} · ${deviceEnv.info.skin.toUpperCase()}`
      : deviceEnv.info.realDeviceName
  );

  function navDestLabel(dest: NavDestination): string {
    switch (dest) {
      case "home":
        return t.navHome;
      case "sources":
        return t.navSources;
      case "bookmarks":
        return t.navBookmarks;
      case "history":
        return t.navHistory;
      case "settings":
        return t.navSettings;
    }
  }

  function updateAccentForMode(mode: "light" | "dark", rawHex: string, debounceMs = 0) {
    const fallback = mode === "dark" ? DEFAULT_DARK_ACCENT : DEFAULT_LIGHT_ACCENT;
    const hex = normalizeHexColor(rawHex, fallback);
    onPatch((d) => {
      if (mode === "dark") {
        d.ui.darkAccent = hex;
      } else {
        d.ui.lightAccent = hex;
      }
    }, debounceMs);
  }

  function resetAccentForMode(mode: "light" | "dark") {
    updateAccentForMode(mode, mode === "dark" ? DEFAULT_DARK_ACCENT : DEFAULT_LIGHT_ACCENT);
  }

  function reorderNav(index: number, delta: -1 | 1) {
    onPatch((d) => {
      d.ui.navOrder = moveNavDestination(d.ui.navOrder, index, delta);
    });
  }

  function resetNavOrder() {
    onPatch((d) => {
      d.ui.navOrder = [...DEFAULT_NAV_ORDER];
    });
  }

  const themeOptions: { value: Theme; label: string }[] = $derived([
    { value: "system", label: t.themeSystem },
    { value: "light", label: t.themeLight },
    { value: "dark", label: t.themeDark },
  ]);

  const readingNotifTimeoutOptions: { value: number; label: string }[] = $derived([
    { value: 15, label: t.readingNotifTimeout15m },
    { value: 30, label: t.readingNotifTimeout30m },
    { value: 60, label: t.readingNotifTimeout1h },
    { value: 120, label: t.readingNotifTimeout2h },
    { value: 0, label: t.readingNotifTimeoutOff },
  ]);

  const readingNotifPrivacyOptions: { value: ReadingNotificationPrivacyMode; label: string }[] =
    $derived([
      { value: "auto", label: t.readingNotifPrivacyAuto },
      { value: "always", label: t.readingNotifPrivacyAlways },
      { value: "off", label: t.readingNotifPrivacyOff },
    ]);

  function resetReadingNotificationSettings() {
    onPatch((d) => {
      d.readingNotification = {
        enabled: true,
        autoDismissMinutes: 30,
        privacyMode: "auto",
      };
    });
  }
</script>

<div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <!-- Appearance -->
  <SettingGroup id="settings-appearance" title={t.appearanceSection}>
    {#snippet headerAction()}
      <button
        type="button"
        onclick={() => onResetSection("appearance")}
        disabled={resettingSection === "appearance"}
        class="setting-icon-btn"
        title={t.resetSectionBtn}
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.colorThemeLabel} layout="responsive">
      <div
        class="inline-grid w-full grid-cols-3 rounded-xl border p-1 sm:w-auto"
        style="border-color: var(--border); background-color: var(--surface-subtle);"
        role="radiogroup"
        aria-label={t.colorThemeLabel}
      >
        {#each themeOptions as opt (opt.value)}
          {@const active = s.theme === opt.value}
          <button
            type="button"
            role="radio"
            aria-checked={active}
            onclick={() => onPatch((d) => (d.theme = opt.value))}
            class="seg-btn"
            class:seg-btn-active={active}
          >
            {#if opt.value === "system"}
              <Monitor size={13} aria-hidden="true" />
            {:else if opt.value === "light"}
              <Sun size={13} aria-hidden="true" />
            {:else}
              <Moon size={13} aria-hidden="true" />
            {/if}
            <span class="truncate">{opt.label}</span>
          </button>
        {/each}
      </div>
    </SettingRow>

    <SettingRow label={t.languageLabel} forId="settings-lang" layout="responsive">
      <select
        id="settings-lang"
        value={s.language}
        onchange={(e) => {
          const lang = e.currentTarget.value as Language;
          onPatch((d) => (d.language = lang));
        }}
        class="setting-select w-full sm:w-44"
      >
        {#each LANGUAGE_OPTIONS as opt (opt.code)}
          <option value={opt.code}>{opt.label}</option>
        {/each}
      </select>
    </SettingRow>
  </SettingGroup>

  <!-- Progressive Disclosure: Accent Color -->
  <SettingAccordion
    id="settings-accent"
    title={t.accentColorTitle}
    description={t.accentColorDesc}
    badge={activeAccentHex.toUpperCase()}
    badgeColor={activeAccentHex}
    bind:open={accentOpen}
  >
    <div class="flex flex-col gap-3.5">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div
          class="inline-flex rounded-lg border p-0.5"
          style="border-color: var(--border); background-color: var(--surface-subtle);"
        >
          <button
            type="button"
            onclick={() => (editingAccentMode = "light")}
            class="palette-tab"
            class:palette-tab-active={editingAccentMode === "light"}
          >
            <Sun size={12} aria-hidden="true" />
            <span>{t.accentModeLight}</span>
          </button>
          <button
            type="button"
            onclick={() => (editingAccentMode = "dark")}
            class="palette-tab"
            class:palette-tab-active={editingAccentMode === "dark"}
          >
            <Moon size={12} aria-hidden="true" />
            <span>{t.accentModeDark}</span>
          </button>
        </div>

        <button
          type="button"
          onclick={() => resetAccentForMode(editingAccentMode)}
          disabled={editedAccentHex ===
            (editingAccentMode === "dark" ? DEFAULT_DARK_ACCENT : DEFAULT_LIGHT_ACCENT)}
          class="setting-btn"
        >
          <RotateCcw size={12} aria-hidden="true" />
          <span>{t.accentResetModeBtn}</span>
        </button>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        {#each editedAccentPresets as preset (preset.hex)}
          {@const selected = editedAccentHex === preset.hex}
          {@const swatchFg = computeAccentTokens(preset.hex, editingAccentMode).accentFg}
          <button
            type="button"
            onclick={() => updateAccentForMode(editingAccentMode, preset.hex)}
            title={preset.label}
            aria-label={preset.label}
            aria-pressed={selected}
            class="gpu-press flex h-8 w-8 shrink-0 items-center justify-center rounded-full border"
            style="background-color: {preset.hex}; color: {swatchFg}; border-color: {selected
              ? 'var(--text)'
              : 'transparent'}; box-shadow: {selected
              ? '0 0 0 2px var(--surface), 0 0 0 3.5px var(--text)'
              : 'inset 0 0 0 1px rgba(128,128,128,0.28)'};"
          >
            {#if selected}
              <span in:badgePop|local={{ duration: 130, start: 0.55 }} class="inline-flex">
                <Check size={14} strokeWidth={2.7} aria-hidden="true" />
              </span>
            {/if}
          </button>
        {/each}

        <label
          class="inline-flex min-h-[34px] cursor-pointer items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium"
          style="border-color: var(--border); background-color: var(--surface-subtle);"
          title={t.accentCustomLabel}
        >
          <input
            type="color"
            value={editedAccentHex}
            aria-label={t.accentCustomLabel}
            oninput={(e) => updateAccentForMode(editingAccentMode, e.currentTarget.value, 80)}
            onchange={(e) => updateAccentForMode(editingAccentMode, e.currentTarget.value)}
            class="h-4 w-4 cursor-pointer rounded border-0 bg-transparent p-0"
          />
          <span class="font-mono uppercase">{editedAccentHex}</span>
        </label>
      </div>

      {#if editedAccentContrast < 3.0}
        <div
          transition:collapseReveal|local
          class="flex items-center gap-2 rounded-xl border px-3 py-2 text-xs"
          style="border-color: rgba(245, 158, 11, 0.45); background-color: rgba(245, 158, 11, 0.1); color: #d97706;"
        >
          <AlertTriangle size={14} class="shrink-0" aria-hidden="true" />
          <span>{t.accentLowContrastHint}</span>
        </div>
      {/if}
    </div>
  </SettingAccordion>

  <!-- Progressive Disclosure: Navigation Order -->
  <SettingAccordion
    id="settings-navigation"
    title={t.navOrderSection}
    description={t.navOrderDesc}
    bind:open={navOrderOpen}
  >
    <div class="flex flex-col gap-2.5">
      <div class="flex justify-end">
        <button
          type="button"
          onclick={resetNavOrder}
          disabled={isDefaultNavOrder}
          class="setting-btn"
          title={t.navResetOrderBtn}
          aria-label={t.navResetOrderBtn}
        >
          <RotateCcw size={12} aria-hidden="true" />
          <span>{t.navResetOrderBtn}</span>
        </button>
      </div>

      <div class="flex flex-col gap-1.5">
        {#each navOrder as dest, idx (dest)}
          <div
            animate:flip={{ duration: flipDuration(180) }}
            class="flex items-center justify-between gap-3 rounded-xl border px-3 py-2"
            style="border-color: var(--border); background-color: var(--surface-subtle);"
          >
            <div class="flex min-w-0 items-center gap-2.5">
              <span
                class="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-[11px] font-semibold"
                style="background-color: var(--surface); color: var(--text-muted);"
              >
                {idx + 1}
              </span>
              <span class="shrink-0" style="color: var(--text-muted);">
                {#if dest === "home"}
                  <Home size={15} aria-hidden="true" />
                {:else if dest === "sources"}
                  <Compass size={15} aria-hidden="true" />
                {:else if dest === "bookmarks"}
                  <Bookmark size={15} aria-hidden="true" />
                {:else if dest === "history"}
                  <Clock size={15} aria-hidden="true" />
                {:else}
                  <SettingsIcon size={15} aria-hidden="true" />
                {/if}
              </span>
              <span class="truncate text-sm font-medium">{navDestLabel(dest)}</span>
            </div>

            <div class="flex shrink-0 items-center gap-1">
              <button
                type="button"
                onclick={() => reorderNav(idx, -1)}
                disabled={idx === 0}
                class="setting-icon-btn"
                title={t.navMoveUp}
                aria-label="{t.navMoveUp}: {navDestLabel(dest)}"
              >
                <ArrowUp size={13} aria-hidden="true" />
              </button>
              <button
                type="button"
                onclick={() => reorderNav(idx, 1)}
                disabled={idx === navOrder.length - 1}
                class="setting-icon-btn"
                title={t.navMoveDown}
                aria-label="{t.navMoveDown}: {navDestLabel(dest)}"
              >
                <ArrowDown size={13} aria-hidden="true" />
              </button>
            </div>
          </div>
        {/each}
      </div>
    </div>
  </SettingAccordion>

  <!-- Chapter Updates & Notifications -->
  <SettingGroup id="settings-updates" title={t.updatesSection}>
    {#snippet headerAction()}
      <button
        type="button"
        onclick={() => updatesStore.checkNow()}
        disabled={updatesStore.checking || appReleaseStore.checking}
        class="setting-btn"
      >
        <RefreshCw
          size={12}
          aria-hidden="true"
          class={updatesStore.checking || appReleaseStore.checking ? "animate-spin" : ""}
        />
        <span>{t.checkNow}</span>
      </button>
      <button
        type="button"
        onclick={() => onResetSection("updates")}
        disabled={resettingSection === "updates"}
        class="setting-icon-btn"
        title={t.resetSectionBtn}
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} aria-hidden="true" />
      </button>
    {/snippet}

    <SettingRow label={t.autoCheckLabel} description={t.autoCheckDesc}>
      <ToggleSwitch
        checked={s.updates.enabled}
        ariaLabel={t.autoCheckLabel}
        onchange={(checked) => onPatch((d) => (d.updates.enabled = checked))}
      />
    </SettingRow>

    <SettingRow label={t.checkIntervalLabel} layout="responsive">
      <div class="flex flex-wrap gap-1.5">
        {#each [1, 3, 6, 12, 24] as hrs (hrs)}
          <button
            type="button"
            onclick={() => onPatch((d) => (d.updates.intervalHours = hrs))}
            class="setting-chip"
            class:setting-chip-active={s.updates.intervalHours === hrs}
            title={t.everyHours(hrs)}
          >
            {hrs}h
          </button>
        {/each}
      </div>
    </SettingRow>

    <SettingRow label={t.notificationsLabel} description={t.notificationsDesc}>
      {#if deviceEnv.isAndroid && !notifPerm.granted}
        <button
          type="button"
          onclick={onRequestNotifPermission}
          class="gpu-press inline-flex min-h-[34px] items-center gap-1 rounded-lg border px-2.5 py-1 text-xs font-semibold"
          style="border-color: var(--accent); color: var(--accent); background-color: var(--accent-soft);"
        >
          <Bell size={12} aria-hidden="true" />
          <span>{t.notifGrantPermissionBtn}</span>
        </button>
      {/if}
      <ToggleSwitch
        checked={s.updates.notifyWindows}
        ariaLabel={t.notificationsLabel}
        onchange={(checked) => onPatch((d) => (d.updates.notifyWindows = checked))}
      />
    </SettingRow>
  </SettingGroup>

  <!-- Reading Progress Notification -->
  <SettingGroup id="settings-reading-notification" title={t.readingNotifSection}>
    {#snippet headerAction()}
      <button
        type="button"
        onclick={resetReadingNotificationSettings}
        class="setting-icon-btn"
        title={t.resetSectionBtn}
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} aria-hidden="true" />
      </button>
    {/snippet}

    <SettingRow label={t.readingNotifEnableLabel} description={t.readingNotifEnableDesc}>
      {#if deviceEnv.isAndroid && !notifPerm.granted}
        <button
          type="button"
          onclick={onRequestNotifPermission}
          class="gpu-press inline-flex min-h-[34px] items-center gap-1 rounded-lg border px-2.5 py-1 text-xs font-semibold"
          style="border-color: var(--accent); color: var(--accent); background-color: var(--accent-soft);"
        >
          <Bell size={12} aria-hidden="true" />
          <span>{t.notifGrantPermissionBtn}</span>
        </button>
      {/if}
      <ToggleSwitch
        checked={s.readingNotification.enabled}
        ariaLabel={t.readingNotifEnableLabel}
        onchange={(checked) => {
          onPatch((d) => (d.readingNotification.enabled = checked));
          if (!checked) {
            readingNotificationStore.dismiss();
          }
        }}
      />
    </SettingRow>

    {#if s.readingNotification.enabled}
      <div transition:collapseReveal|local class="rn-sub-rows">
        <SettingRow label={t.readingNotifTimeoutLabel} layout="responsive">
          <div class="flex flex-wrap gap-1.5">
            {#each readingNotifTimeoutOptions as opt (opt.value)}
              <button
                type="button"
                onclick={() => onPatch((d) => (d.readingNotification.autoDismissMinutes = opt.value))}
                class="setting-chip"
                class:setting-chip-active={s.readingNotification.autoDismissMinutes === opt.value}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </SettingRow>

        <SettingRow
          label={t.readingNotifPrivacyLabel}
          description={t.readingNotifPrivacyDesc}
          layout="responsive"
        >
          <div
            class="inline-grid w-full grid-cols-3 rounded-xl border p-1 sm:w-auto"
            style="border-color: var(--border); background-color: var(--surface-subtle);"
            role="radiogroup"
            aria-label={t.readingNotifPrivacyLabel}
          >
            {#each readingNotifPrivacyOptions as opt (opt.value)}
              {@const active = s.readingNotification.privacyMode === opt.value}
              <button
                type="button"
                role="radio"
                aria-checked={active}
                onclick={() => onPatch((d) => (d.readingNotification.privacyMode = opt.value))}
                class="seg-btn"
                class:seg-btn-active={active}
              >
                <span class="truncate">{opt.label}</span>
              </button>
            {/each}
          </div>
        </SettingRow>
      </div>
    {/if}
  </SettingGroup>

  <!-- Device Identity & App Release Updates -->
  <SettingGroup id="settings-device" title={t.deviceIdentitySection}>
    {#snippet headerAction()}
      <button
        type="button"
        onclick={() => onResetSection("device")}
        disabled={resettingSection === "device"}
        class="setting-icon-btn"
        title={t.resetSectionBtn}
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} aria-hidden="true" />
      </button>
    {/snippet}

    <SettingRow
      label={t.deviceCustomNameLabel}
      description={deviceDetectedSub}
      forId="settings-device-name"
      layout="responsive"
    >
      <div class="flex w-full items-center gap-1.5 sm:w-56">
        <input
          id="settings-device-name"
          type="text"
          maxlength="48"
          value={s.device.customName ?? ""}
          placeholder={deviceEnv.info.realDeviceName}
          oninput={(e) => {
            const val = e.currentTarget.value;
            onPatch((d) => {
              d.device.customName = val.trim() ? val : null;
            }, 300);
          }}
          class="setting-input min-w-0 flex-1"
        />
        {#if s.device.customName}
          <span transition:badgePop|local class="inline-flex">
            <button
              type="button"
              onclick={() => onPatch((d) => (d.device.customName = null))}
              class="setting-icon-btn"
              title={t.deviceResetName}
              aria-label={t.deviceResetName}
            >
              <X size={13} aria-hidden="true" />
            </button>
          </span>
        {/if}
      </div>
    </SettingRow>
  </SettingGroup>

  <!-- App Updates -->
  <SettingGroup id="settings-app-updates" title={t.appUpdatesSection}>
    <SettingRow
      label={`RtMaga v${appReleaseStore.currentVersion}`}
      description={appReleaseStore.checkStatus === "idle" && !appReleaseStore.release?.updateAvailable
        ? t.settingsUpToDateShort
        : undefined}
      layout="responsive"
    >
      <div class="flex flex-wrap items-center gap-2">
        {#if appReleaseStore.release?.updateAvailable}
          <button
            type="button"
            onclick={() => appReleaseStore.openPrompt()}
            class="gpu-press inline-flex min-h-[34px] items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold"
            style="background-color: var(--accent); color: var(--accent-fg);"
          >
            <Download size={12} aria-hidden="true" />
            <span>v{appReleaseStore.release.latestVersion}</span>
          </button>
        {/if}
        <button
          type="button"
          onclick={() => appReleaseStore.checkNow()}
          disabled={appReleaseStore.checking}
          class="setting-btn"
        >
          <RefreshCw
            size={12}
            aria-hidden="true"
            class={appReleaseStore.checking ? "animate-spin" : ""}
          />
          <span>{t.checkReleaseNow}</span>
        </button>
      </div>

      {#snippet below()}
        {#if appReleaseStore.checkStatus === "checking"}
          <div
            transition:collapseReveal|local
            class="flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium"
            style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text-muted);"
          >
            <Loader2 size={13} class="shrink-0 animate-spin" style="color: var(--accent);" />
            <span>{t.releaseStatusChecking}</span>
          </div>
        {:else if appReleaseStore.release?.updateAvailable}
          <div
            transition:collapseReveal|local
            class="flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium"
            style="background-color: var(--accent-soft); border-color: var(--accent); color: var(--accent);"
          >
            <Sparkles size={13} class="shrink-0" aria-hidden="true" />
            <span>{t.releaseAvailableBanner(appReleaseStore.release.latestVersion)}</span>
          </div>
        {:else if appReleaseStore.checkStatus === "up_to_date" && appReleaseStore.statusMessage}
          <div
            transition:collapseReveal|local
            class="flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium"
            style="background-color: rgba(16, 185, 129, 0.1); border-color: rgba(16, 185, 129, 0.45); color: #10b981;"
          >
            <CheckCircle2 size={13} class="shrink-0" aria-hidden="true" />
            <span>{appReleaseStore.statusMessage}</span>
          </div>
        {:else if appReleaseStore.statusMessage && (appReleaseStore.checkStatus === "server_unavailable" || appReleaseStore.checkStatus === "invalid_metadata" || appReleaseStore.checkStatus === "rate_limited" || appReleaseStore.checkStatus === "network_error")}
          <div
            transition:collapseReveal|local
            class="flex items-start gap-2 rounded-xl border px-3 py-2 text-xs font-medium"
            style="background-color: rgba(239, 68, 68, 0.08); border-color: var(--danger); color: var(--danger);"
          >
            <AlertCircle size={13} class="mt-0.5 shrink-0" aria-hidden="true" />
            <span class="break-words">{appReleaseStore.statusMessage}</span>
          </div>
        {/if}
      {/snippet}
    </SettingRow>

    <SettingRow label={t.checkAppUpdatesLabel}>
      <ToggleSwitch
        checked={s.updates.checkAppUpdates}
        ariaLabel={t.checkAppUpdatesLabel}
        onchange={(checked) => onPatch((d) => (d.updates.checkAppUpdates = checked))}
      />
    </SettingRow>
  </SettingGroup>
</div>

<style>
  .seg-btn {
    display: inline-flex;
    min-height: 2rem;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    padding: 0.3rem 0.65rem;
    border: none;
    border-radius: 0.55rem;
    background: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 500;
    cursor: pointer;
    transition:
      background-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1)),
      color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1));
  }

  .seg-btn:hover {
    color: var(--text);
  }

  .seg-btn-active {
    background-color: var(--surface);
    color: var(--text);
    font-weight: 600;
    box-shadow: var(--shadow-sm);
  }

  .palette-tab {
    display: inline-flex;
    min-height: 1.9rem;
    align-items: center;
    gap: 0.35rem;
    padding: 0.25rem 0.6rem;
    border: none;
    border-radius: 0.45rem;
    background: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }

  .palette-tab-active {
    background-color: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-sm);
  }

  .setting-select,
  .setting-input {
    min-height: 2.25rem;
    border-radius: 0.65rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text);
    padding: 0.4rem 0.7rem;
    font-size: 0.8125rem;
    outline: none;
  }

  .setting-select:focus,
  .setting-input:focus {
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
    transition:
      border-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1)),
      background-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1)),
      color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1));
  }

  .setting-chip-active {
    border-color: var(--accent);
    background-color: var(--accent-soft);
    color: var(--accent);
  }

  .setting-btn {
    display: inline-flex;
    min-height: 2.1rem;
    align-items: center;
    gap: 0.35rem;
    padding: 0.35rem 0.7rem;
    border-radius: 0.65rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-btn:hover:not(:disabled) {
    background-color: var(--surface-hover);
  }

  .setting-btn:disabled {
    opacity: 0.45;
    cursor: default;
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

  .rn-sub-rows > :global(* + *) {
    border-top: 1px solid var(--border);
  }
</style>
