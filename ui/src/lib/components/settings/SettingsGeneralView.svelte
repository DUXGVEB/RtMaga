<script lang="ts">
  import {
    AlertCircle,
    Bell,
    Bookmark,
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
    Sun,
    X,
  } from "lucide-svelte";
  import { flip } from "svelte/animate";
  import { LANGUAGE_OPTIONS, type FullDictionary } from "../../i18n";
  import { badgePop, collapseReveal, flipDuration, pressable, viewReveal } from "../../motion";
  import { appReleaseStore } from "../../stores/appRelease.svelte";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import { readingNotificationStore } from "../../stores/readingNotification.svelte";
  import { updatesStore } from "../../stores/updates.svelte";
  import {
    DEFAULT_NAV_ORDER,
    moveNavDestination,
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
    navOrderOpen = $bindable(false),
    onPatch,
    onResetSection,
    onRequestNotifPermission,
  }: Props = $props();

  const navOrder = $derived(normalizeNavOrder(s.ui.navOrder));
  const isDefaultNavOrder = $derived(navOrder.every((d, i) => d === DEFAULT_NAV_ORDER[i]));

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

  let navRowEl = $state<HTMLDivElement | null>(null);
  let dragDest = $state<NavDestination | null>(null);
  let dragOffsetX = $state(0);
  let previewOrder = $state<NavDestination[] | null>(null);
  let dragStartX = 0;
  let dragPointerId: number | null = null;
  let dragActive = false;
  const NAV_DRAG_SLOP_PX = 6;

  const displayNavOrder = $derived(previewOrder ?? navOrder);

  function onNavPointerDown(e: PointerEvent, dest: NavDestination) {
    if (e.button !== 0 && e.pointerType === "mouse") return;
    dragPointerId = e.pointerId;
    dragStartX = e.clientX;
    dragActive = false;
    dragDest = dest;
    dragOffsetX = 0;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onNavPointerMove(e: PointerEvent) {
    if (dragPointerId !== e.pointerId || !dragDest || !navRowEl) return;
    const dx = e.clientX - dragStartX;
    if (!dragActive && Math.abs(dx) < NAV_DRAG_SLOP_PX) return;
    dragActive = true;
    e.preventDefault();
    const items = Array.from(navRowEl.querySelectorAll<HTMLElement>("[data-nav-dest]"));
    const order = [...(previewOrder ?? navOrder)];
    const from = order.indexOf(dragDest);
    let target = from;
    for (let i = 0; i < items.length; i++) {
      const r = items[i].getBoundingClientRect();
      if (e.clientX >= r.left && e.clientX <= r.right) {
        target = i;
        break;
      }
    }
    if (target !== from) {
      const draggedEl = items[from];
      const before = draggedEl?.getBoundingClientRect().left ?? 0;
      order.splice(from, 1);
      order.splice(target, 0, dragDest);
      previewOrder = order;
      const after = items[target]?.getBoundingClientRect().left ?? before;
      dragStartX += after - before;
    }
    dragOffsetX = e.clientX - dragStartX;
  }

  function onNavPointerEnd(e: PointerEvent) {
    if (dragPointerId !== e.pointerId) return;
    const committed = previewOrder;
    dragPointerId = null;
    dragDest = null;
    dragOffsetX = 0;
    dragActive = false;
    previewOrder = null;
    if (committed && committed.some((d, i) => d !== navOrder[i])) {
      onPatch((d) => {
        d.ui.navOrder = committed;
      });
    }
  }

  function onNavKeyDown(e: KeyboardEvent, idx: number) {
    const delta = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    if (!delta) return;
    e.preventDefault();
    const updated = moveNavDestination(navOrder, idx, delta);
    if (updated.some((d, i) => d !== navOrder[i])) {
      onPatch((d) => {
        d.ui.navOrder = updated;
      });
    }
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
        privacyMode: "auto",
      };
    });
  }
</script>

<div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <SettingGroup id="settings-appearance" title={t.appearanceSection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("appearance")}
        disabled={resettingSection === "appearance"}
        class="setting-icon-btn press-spring"
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.colorThemeLabel} layout="responsive">
      <div
        class="inset-field inline-grid w-full grid-cols-3 rounded-[12px] p-1 sm:w-auto"
        role="radiogroup"
        aria-label={t.colorThemeLabel}
      >
        {#each themeOptions as opt (opt.value)}
          {@const active = s.theme === opt.value}
          <button
            type="button"
            role="radio"
            aria-checked={active}
            use:pressable
            onclick={() => onPatch((d) => (d.theme = opt.value))}
            class="seg-btn press-spring"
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

  <SettingAccordion id="settings-navigation" title={t.navOrderSection} bind:open={navOrderOpen}>
    <div class="flex flex-col gap-3">
      <div class="flex items-center justify-end">
        <button
          type="button"
          use:pressable
          onclick={resetNavOrder}
          disabled={isDefaultNavOrder}
          class="setting-btn press-spring"
        >
          <RotateCcw size={12} />
          <span>{t.resetSectionBtn}</span>
        </button>
      </div>

      <div bind:this={navRowEl} class="nav-dnd-row">
        {#each displayNavOrder as dest, idx (dest)}
          <div
            animate:flip={{ duration: flipDuration(160) }}
            data-nav-dest={dest}
            role="button"
            tabindex="0"
            aria-label="{idx + 1}. {navDestLabel(dest)}"
            class="nav-dnd-item"
            class:nav-dnd-item-dragging={dragDest === dest && dragOffsetX !== 0}
            style="transform: translateX({dragDest === dest ? dragOffsetX : 0}px);"
            onpointerdown={(e) => onNavPointerDown(e, dest)}
            onpointermove={onNavPointerMove}
            onpointerup={onNavPointerEnd}
            onpointercancel={onNavPointerEnd}
            onkeydown={(e) => onNavKeyDown(e, idx)}
          >
            {#if dest === "home"}
              <Home size={18} />
            {:else if dest === "sources"}
              <Compass size={18} />
            {:else if dest === "bookmarks"}
              <Bookmark size={18} />
            {:else if dest === "history"}
              <Clock size={18} />
            {:else}
              <SettingsIcon size={18} />
            {/if}
          </div>
        {/each}
      </div>
    </div>
  </SettingAccordion>

  <SettingGroup id="settings-updates" title={t.updatesSection}>
    {#snippet headerAction()}
      {@const checkingAny = updatesStore.checking || appReleaseStore.checking}
      <button
        type="button"
        use:pressable
        onclick={() => updatesStore.toggleCheck()}
        class="setting-btn press-spring"
      >
        <RefreshCw size={12} class={checkingAny ? "animate-spin" : ""} />
        <span>{checkingAny ? t.cancel : t.checkNow}</span>
      </button>
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("updates")}
        disabled={resettingSection === "updates"}
        class="setting-icon-btn press-spring"
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.autoCheckLabel}>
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
            use:pressable
            onclick={() => onPatch((d) => (d.updates.intervalHours = hrs))}
            class="setting-chip press-spring"
            class:setting-chip-active={s.updates.intervalHours === hrs}
          >
            {t.hoursShort(hrs)}
          </button>
        {/each}
      </div>
    </SettingRow>

    <SettingRow label={t.notificationsLabel}>
      {#if !notifPerm.granted}
        <button
          type="button"
          use:pressable
          onclick={onRequestNotifPermission}
          class="btn-primary press-spring h-8 rounded-[10px] px-2.5 text-[12px]"
        >
          <Bell size={12} />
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

  <SettingGroup id="settings-reading-notification" title={t.readingNotifSection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={resetReadingNotificationSettings}
        class="setting-icon-btn press-spring"
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.readingNotifEnableLabel}>
      {#if !notifPerm.granted}
        <button
          type="button"
          use:pressable
          onclick={onRequestNotifPermission}
          class="btn-primary press-spring h-8 rounded-[10px] px-2.5 text-[12px]"
        >
          <Bell size={12} />
          <span>{t.notifGrantPermissionBtn}</span>
        </button>
      {/if}
      <ToggleSwitch
        checked={s.readingNotification.enabled}
        ariaLabel={t.readingNotifEnableLabel}
        onchange={(checked) => {
          onPatch((d) => (d.readingNotification.enabled = checked));
          if (!checked) readingNotificationStore.dismiss();
        }}
      />
    </SettingRow>

    {#if s.readingNotification.enabled}
      <div transition:collapseReveal|local class="rn-sub-rows">
        <SettingRow label={t.readingNotifPrivacyLabel} layout="responsive">
          <div
            class="inset-field inline-grid w-full grid-cols-3 rounded-[12px] p-1 sm:w-auto"
            role="radiogroup"
            aria-label={t.readingNotifPrivacyLabel}
          >
            {#each readingNotifPrivacyOptions as opt (opt.value)}
              {@const active = s.readingNotification.privacyMode === opt.value}
              <button
                type="button"
                role="radio"
                aria-checked={active}
                use:pressable
                onclick={() => onPatch((d) => (d.readingNotification.privacyMode = opt.value))}
                class="seg-btn press-spring"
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

  <SettingGroup id="settings-device" title={t.deviceIdentitySection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("device")}
        disabled={resettingSection === "device"}
        class="setting-icon-btn press-spring"
        aria-label={t.resetSectionBtn}
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.deviceCustomNameLabel} forId="settings-device-name" layout="responsive">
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
              use:pressable
              onclick={() => onPatch((d) => (d.device.customName = null))}
              class="setting-icon-btn press-spring"
              aria-label={t.deviceResetName}
            >
              <X size={13} />
            </button>
          </span>
        {/if}
      </div>
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-app-updates" title={t.appUpdatesSection}>
    <div class="px-4 py-3.5">
      <div class="flex min-h-[28px] flex-nowrap items-center gap-2">
        <span class="min-w-0 flex-1 truncate text-[14px] font-semibold" style="color: var(--text);">
          RtMaga v{appReleaseStore.currentVersion}
        </span>
        <button
          type="button"
          use:pressable
          onclick={() => appReleaseStore.checkNow()}
          disabled={appReleaseStore.checking}
          class="setting-btn press-spring shrink-0"
        >
          <RefreshCw size={12} class={appReleaseStore.checking ? "animate-spin" : ""} />
          <span>{t.checkReleaseNow}</span>
        </button>
        {#if appReleaseStore.release?.updateAvailable}
          <button
            type="button"
            use:pressable
            onclick={() => appReleaseStore.openPrompt()}
            class="btn-primary press-spring h-8 shrink-0 rounded-[10px] px-3 text-[12px]"
          >
            <Download size={12} />
            <span>v{appReleaseStore.release.latestVersion}</span>
          </button>
        {/if}
      </div>

      {#if appReleaseStore.checkStatus === "checking"}
        <div
          transition:collapseReveal|local
          class="inset-field mt-3 flex items-center gap-2 px-3 py-2 text-[12px] font-medium"
          style="color: var(--text-muted);"
        >
          <Loader2 size={13} class="shrink-0 animate-spin" />
          <span>{t.releaseStatusChecking}</span>
        </div>
      {:else if appReleaseStore.release?.updateAvailable}
        <div
          transition:collapseReveal|local
          class="inset-field mt-3 flex items-center gap-2 px-3 py-2 text-[12px] font-semibold"
          style="color: var(--text);"
        >
          <span>{t.releaseAvailableBanner(appReleaseStore.release.latestVersion)}</span>
        </div>
      {:else if appReleaseStore.checkStatus === "up_to_date" && appReleaseStore.statusMessage}
        <div
          transition:collapseReveal|local
          class="inset-field mt-3 flex items-center gap-2 px-3 py-2 text-[12px] font-medium"
          style="color: var(--text);"
        >
          <CheckCircle2 size={13} class="shrink-0" />
          <span>{appReleaseStore.statusMessage}</span>
        </div>
      {:else if appReleaseStore.statusMessage && (appReleaseStore.checkStatus === "server_unavailable" || appReleaseStore.checkStatus === "invalid_metadata" || appReleaseStore.checkStatus === "rate_limited" || appReleaseStore.checkStatus === "network_error")}
        <div
          transition:collapseReveal|local
          class="inset-field mt-3 flex items-start gap-2 px-3 py-2 text-[12px] font-medium"
          style="color: var(--red-text);"
        >
          <AlertCircle size={13} class="mt-0.5 shrink-0" />
          <span class="break-words">{appReleaseStore.statusMessage}</span>
        </div>
      {/if}
    </div>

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
  .nav-dnd-row {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background-color: var(--surface-inset);
  }

  .nav-dnd-item {
    display: flex;
    flex: 1 1 0;
    min-width: 44px;
    height: 44px;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--border);
    border-radius: 12px;
    background-color: var(--surface);
    color: var(--text);
    cursor: grab;
    touch-action: none;
    user-select: none;
  }

  .nav-dnd-item-dragging {
    z-index: 1;
    cursor: grabbing;
    border-color: var(--text);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .seg-btn {
    display: inline-flex;
    min-height: 34px;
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

  .seg-btn-active {
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .setting-select,
  .setting-input {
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

  .setting-select:focus,
  .setting-input:focus {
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
    cursor: pointer;
  }

  .setting-chip-active {
    border-color: var(--primary-fill);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  .setting-btn {
    display: inline-flex;
    min-height: 34px;
    align-items: center;
    gap: 6px;
    padding: 4px 12px;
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

  .rn-sub-rows > :global(* + *) {
    border-top: 1px solid var(--divider);
  }
</style>
