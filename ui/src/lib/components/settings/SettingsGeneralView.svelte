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
    Image as ImageIcon,
    Loader2,
    Monitor,
    Moon,
    RefreshCw,
    RotateCcw,
    Settings as SettingsIcon,
    Sun,
    Trash2,
    X,
  } from "lucide-svelte";
  import { onDestroy } from "svelte";
  import { api, formatAppError } from "../../api";
  import { MAX_BACKGROUND_BLUR_PX } from "../../backgroundMedia";
  import { LANGUAGE_OPTIONS, type FullDictionary } from "../../i18n";
  import { badgePop, collapseReveal, pressable, springSegmentedPill } from "../../motion";
  import CollapsiblePanel from "../CollapsiblePanel.svelte";
  import { appReleaseStore } from "../../stores/appRelease.svelte";
  import { deviceEnv } from "../../stores/deviceEnv.svelte";
  import { readingNotificationStore } from "../../stores/readingNotification.svelte";
  import { settingsStore } from "../../stores/settings.svelte";
  import { toasts } from "../../stores/toast.svelte";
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
    PickedBackgroundPreview,
    ReadingNotificationPrivacyMode,
    Settings,
    SettingsSection,
    Theme,
  } from "../../types";
  import BackgroundCropModal from "../BackgroundCropModal.svelte";
  import GlassDialog from "../GlassDialog.svelte";
  import RangeSlider from "../RangeSlider.svelte";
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
  let dragPointerId: number | null = null;
  let dragActive = $state(false);
  let dragRowLeft = 0;
  let dragSlotWidth = 0;
  let dragGrabOffsetInSlot = 0;
  let dragStartClientX = 0;
  const NAV_DRAG_SLOP_PX = 4;

  const displayNavOrder = $derived(previewOrder ?? navOrder);

  function slotCenterX(slotIdx: number): number {
    return dragRowLeft + (slotIdx + 0.5) * dragSlotWidth;
  }

  function onNavPointerDown(e: PointerEvent, dest: NavDestination) {
    if (e.button !== 0 && e.pointerType === "mouse") return;
    if (!navRowEl) return;
    const order = previewOrder ?? navOrder;
    const idx = order.indexOf(dest);
    if (idx < 0) return;

    const rowRect = navRowEl.getBoundingClientRect();
    const padX = 6;
    const innerWidth = Math.max(1, rowRect.width - padX * 2);
    dragRowLeft = rowRect.left + padX;
    dragSlotWidth = innerWidth / order.length;
    dragStartClientX = e.clientX;
    dragGrabOffsetInSlot = e.clientX - slotCenterX(idx);
    dragPointerId = e.pointerId;
    dragActive = false;
    dragDest = dest;
    dragOffsetX = 0;
    try {
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    } catch {
    }
  }

  function onNavPointerMove(e: PointerEvent) {
    if (dragPointerId !== e.pointerId || !dragDest || dragSlotWidth <= 0) return;
    const rawMove = e.clientX - dragStartClientX;
    if (!dragActive && Math.abs(rawMove) < NAV_DRAG_SLOP_PX) return;
    dragActive = true;
    e.preventDefault();

    const order = [...(previewOrder ?? navOrder)];
    const count = order.length;
    const from = order.indexOf(dragDest);
    if (from < 0) return;

    const pointerCenter = e.clientX - dragGrabOffsetInSlot;
    const rawSlot = Math.floor((pointerCenter - dragRowLeft) / dragSlotWidth);
    const target = Math.max(0, Math.min(count - 1, rawSlot));

    let currentIdx = from;
    if (target !== from) {
      order.splice(from, 1);
      order.splice(target, 0, dragDest);
      previewOrder = order;
      currentIdx = target;
    }

    const offset = pointerCenter - slotCenterX(currentIdx);
    const maxSlack = dragSlotWidth * 0.65;
    dragOffsetX = Math.max(-maxSlack, Math.min(maxSlack, offset));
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

  let pickingBackground = $state(false);
  let applyingBackground = $state(false);
  let removingBackground = $state(false);
  let pendingWarning = $state<PickedBackgroundPreview | null>(null);
  let warningSnapshot = $state<PickedBackgroundPreview | null>(null);
  let pendingCrop = $state<PickedBackgroundPreview | null>(null);

  $effect(() => {
    if (pendingWarning) {
      warningSnapshot = pendingWarning;
    }
  });

  const customBg = $derived(s.ui.background);
  const hasCustomBg = $derived(customBg.kind !== "none" && Boolean(customBg.fileName));
  const isDarkTheme = $derived(settingsStore.resolvedTheme === "dark");
  const activeBgBlurLabel = $derived(isDarkTheme ? t.bgBlurDarkLabel : t.bgBlurLightLabel);
  const activeBgBlurPx = $derived(isDarkTheme ? customBg.darkBlurPx : customBg.lightBlurPx);
  const bgStatusLabel = $derived(
    customBg.kind === "image"
      ? t.bgTypeImage
      : customBg.kind === "video"
        ? t.bgTypeVideo
        : t.bgTypeNone
  );

  function formatBgError(err: unknown): string {
    const raw =
      typeof err === "object" && err !== null && "message" in err
        ? String((err as { message?: unknown }).message ?? "")
        : err instanceof Error
          ? err.message
          : String(err ?? "");
    if (raw.includes("SIZE_EXCEEDED") || raw.includes("200 MB")) {
      return t.bgSizeExceededError;
    }
    if (raw.includes("UNSUPPORTED_FORMAT") || raw.toLowerCase().includes("unsupported")) {
      return t.bgUnsupportedError;
    }
    return formatAppError(err, s.language).detail;
  }

  async function handleChooseBackground() {
    if (pickingBackground || applyingBackground || removingBackground) return;
    pickingBackground = true;
    try {
      const picked = await api.pickCustomBackground();
      if (picked.cancelled || !picked.stagingName || picked.mediaKind === "none") {
        return;
      }
      if (picked.needsWarning) {
        pendingWarning = picked;
        return;
      }
      if (picked.mediaKind === "image") {
        pendingCrop = picked;
      } else {
        await commitPickedVideo(picked);
      }
    } catch (err) {
      toasts.push(formatBgError(err), "error", 3800);
    } finally {
      pickingBackground = false;
    }
  }

  async function commitPickedVideo(picked: PickedBackgroundPreview) {
    if (!picked.stagingName) return;
    applyingBackground = true;
    try {
      const saved = await api.commitCustomBackgroundVideo(
        picked.stagingName,
        picked.mimeType ?? "video/mp4"
      );
      settingsStore.applyExternal(saved);
      pendingWarning = null;
      toasts.push(t.bgAppliedToast, "success", 2000);
    } catch (err) {
      void api.discardStagedBackground(picked.stagingName).catch(() => {});
      pendingWarning = null;
      toasts.push(formatBgError(err), "error", 3800);
    } finally {
      applyingBackground = false;
    }
  }

  async function handleWarningCancel() {
    const staged = pendingWarning?.stagingName ?? null;
    pendingWarning = null;
    if (staged) {
      await api.discardStagedBackground(staged).catch(() => {});
    }
  }

  async function handleWarningContinue() {
    const picked = pendingWarning;
    if (!picked || applyingBackground) return;
    if (picked.mediaKind === "image") {
      pendingWarning = null;
      pendingCrop = picked;
      return;
    }
    await commitPickedVideo(picked);
  }

  async function handleCropCancel() {
    const staged = pendingCrop?.stagingName ?? null;
    pendingCrop = null;
    if (staged) {
      await api.discardStagedBackground(staged).catch(() => {});
    }
  }

  async function handleCropApply(croppedBase64: string) {
    const picked = pendingCrop;
    if (!picked?.stagingName || applyingBackground) return;
    applyingBackground = true;
    try {
      const saved = await api.commitCustomBackgroundImage(
        picked.stagingName,
        croppedBase64 || null
      );
      settingsStore.applyExternal(saved);
      pendingCrop = null;
      toasts.push(t.bgAppliedToast, "success", 2000);
    } catch (err) {
      void api.discardStagedBackground(picked.stagingName).catch(() => {});
      pendingCrop = null;
      toasts.push(formatBgError(err), "error", 3800);
    } finally {
      applyingBackground = false;
    }
  }

  async function handleRemoveBackground() {
    if (removingBackground || applyingBackground || !hasCustomBg) return;
    removingBackground = true;
    try {
      const saved = await api.clearCustomBackground();
      settingsStore.applyExternal(saved);
      toasts.push(t.bgRemovedToast, "info", 2000);
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      removingBackground = false;
    }
  }

  onDestroy(() => {
    const staged = pendingWarning?.stagingName ?? pendingCrop?.stagingName ?? null;
    if (staged) {
      void api.discardStagedBackground(staged).catch(() => {});
    }
  });
</script><div class="flex flex-col gap-5">
  <SettingGroup id="settings-appearance" title={t.appearanceSection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("appearance")}
        disabled={resettingSection === "appearance"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.colorThemeLabel} layout="row">
      <div
        use:springSegmentedPill={s.theme}
        class="inset-field inline-grid grid-cols-3 rounded-[12px] p-1"
        role="radiogroup"
        aria-label={t.colorThemeLabel}
      >
        {#each themeOptions as opt (opt.value)}
          {@const active = s.theme === opt.value}
          <button
            type="button"
            role="radio"
            aria-checked={active}
            aria-label={opt.label}
            title={opt.label}
            use:pressable
            onclick={() => onPatch((d) => (d.theme = opt.value))}
            class="seg-btn seg-btn-icon press-spring"
            class:seg-btn-active={active}
          >
            {#if opt.value === "system"}
              <Monitor size={15} aria-hidden="true" />
            {:else if opt.value === "light"}
              <Sun size={15} aria-hidden="true" />
            {:else}
              <Moon size={15} aria-hidden="true" />
            {/if}
          </button>
        {/each}
      </div>
    </SettingRow>

    <SettingRow label={t.languageLabel} forId="settings-lang" layout="row">
      <select
        id="settings-lang"
        value={s.language}
        onchange={(e) => {
          const lang = e.currentTarget.value as Language;
          onPatch((d) => (d.language = lang));
        }}
        class="setting-select w-auto max-w-[165px]"
      >
        {#each LANGUAGE_OPTIONS as opt (opt.code)}
          <option value={opt.code}>{opt.label}</option>
        {/each}
      </select>
    </SettingRow>

    <SettingRow label={t.bgChooseTitle} layout="row">
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          use:pressable
          disabled={pickingBackground || applyingBackground}
          onclick={() => void handleChooseBackground()}
          class="setting-btn press-spring whitespace-nowrap"
        >
          {#if pickingBackground || applyingBackground}
            <Loader2 size={13} class="animate-spin" />
          {:else}
            <ImageIcon size={13} />
          {/if}
          <span>{t.bgChooseBtn}</span>
        </button>

        {#if hasCustomBg}
          <button
            type="button"
            use:pressable
            disabled={removingBackground || applyingBackground}
            onclick={() => void handleRemoveBackground()}
            aria-label={t.bgRemoveBtn}
            title={t.bgRemoveBtn}
            class="setting-icon-btn press-spring"
            style="color: var(--red-text);"
          >
            <Trash2 size={14} />
          </button>
        {/if}
      </div>
    </SettingRow>

    <CollapsiblePanel
      open={hasCustomBg}
      contentClass="rn-sub-rows border-t"
      contentStyle="border-color: var(--divider);"
    >
      <SettingRow label={activeBgBlurLabel} layout="row">
        <div class="flex w-[132px] items-center gap-2.5 sm:w-44">
          <RangeSlider
            min={0}
            max={MAX_BACKGROUND_BLUR_PX}
            step={1}
            value={activeBgBlurPx}
            ariaLabel={activeBgBlurLabel}
            onInput={(val) => {
              const dark = settingsStore.resolvedTheme === "dark";
              onPatch((d) => {
                if (dark) {
                  d.ui.background.darkBlurPx = val;
                } else {
                  d.ui.background.lightBlurPx = val;
                }
              }, 120);
            }}
            class="min-w-0 flex-1"
          />
          <span
            class="w-9 text-right text-[12px] font-semibold tabular-nums"
            style="color: var(--text-muted);"
          >
            {activeBgBlurPx}px
          </span>
        </div>
      </SettingRow>

      {#if customBg.kind === "video"}
        <SettingRow label={t.bgVideoMutedLabel}>
          <ToggleSwitch
            checked={customBg.videoMuted}
            ariaLabel={t.bgVideoMutedLabel}
            onchange={(checked) => {
              onPatch((d) => {
                d.ui.background.videoMuted = checked;
              });
            }}
          />
        </SettingRow>
      {/if}
    </CollapsiblePanel>
  </SettingGroup>

  <SettingAccordion id="settings-navigation" title={t.navOrderSection} bind:open={navOrderOpen}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={resetNavOrder}
        disabled={isDefaultNavOrder}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <div bind:this={navRowEl} class="nav-dnd-row">
      {#each displayNavOrder as dest, idx (dest)}
        <div
          data-nav-dest={dest}
          role="button"
          tabindex="0"
          aria-label="{idx + 1}. {navDestLabel(dest)}"
          title={navDestLabel(dest)}
          class="nav-dnd-item"
          class:nav-dnd-item-dragging={dragDest === dest && dragActive}
          style="transform: translate3d({dragDest === dest ? dragOffsetX : 0}px, 0, 0);"
          onpointerdown={(e) => onNavPointerDown(e, dest)}
          onpointermove={onNavPointerMove}
          onpointerup={onNavPointerEnd}
          onpointercancel={onNavPointerEnd}
          onkeydown={(e) => onNavKeyDown(e, idx)}
        >
          {#if dest === "home"}
            <Home size={19} />
          {:else if dest === "sources"}
            <Compass size={19} />
          {:else if dest === "bookmarks"}
            <Bookmark size={19} />
          {:else if dest === "history"}
            <Clock size={19} />
          {:else}
            <SettingsIcon size={19} />
          {/if}
        </div>
      {/each}
    </div>
  </SettingAccordion>

  <SettingGroup id="settings-updates" title={t.updatesSection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("updates")}
        disabled={resettingSection === "updates"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.checkUpdates}>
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
    </SettingRow>

    <SettingRow label={t.autoCheckLabel}>
      <ToggleSwitch
        checked={s.updates.enabled}
        ariaLabel={t.autoCheckLabel}
        onchange={(checked) => onPatch((d) => (d.updates.enabled = checked))}
      />
    </SettingRow>

    <SettingRow label={t.checkIntervalLabel} layout="stack">
      <div class="flex flex-wrap items-center gap-1.5">
        {#each [1, 3, 6, 12, 24] as hrs (hrs)}
          <button
            type="button"
            use:pressable
            onclick={() => onPatch((d) => (d.updates.intervalHours = hrs))}
            class="setting-chip press-spring min-h-[30px] px-2.5 text-[11.5px] whitespace-nowrap"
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
          class="btn-primary press-spring h-8 rounded-[10px] px-3 text-[12px]"
        >
          <Bell size={12} />
          <span>{t.notifGrantPermissionBtn}</span>
        </button>
      {:else}
        <ToggleSwitch
          checked={s.updates.notifyWindows}
          ariaLabel={t.notificationsLabel}
          onchange={(checked) => onPatch((d) => (d.updates.notifyWindows = checked))}
        />
      {/if}
    </SettingRow>

    <SettingRow label={t.updatesWifiOnlyLabel}>
      <ToggleSwitch
        checked={s.updates.backgroundNetwork === "wifi_only"}
        ariaLabel={t.updatesWifiOnlyLabel}
        onchange={(checked) =>
          onPatch((d) => (d.updates.backgroundNetwork = checked ? "wifi_only" : "any"))}
      />
    </SettingRow>

    <SettingRow label={t.updatesSkipCompletedLabel}>
      <ToggleSwitch
        checked={s.updates.completedPolicy === "skip"}
        ariaLabel={t.updatesSkipCompletedLabel}
        onchange={(checked) =>
          onPatch((d) => (d.updates.completedPolicy = checked ? "skip" : "include"))}
      />
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-reading-notification" title={t.readingNotifSection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={resetReadingNotificationSettings}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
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
          class="btn-primary press-spring h-8 rounded-[10px] px-3 text-[12px]"
        >
          <Bell size={12} />
          <span>{t.notifGrantPermissionBtn}</span>
        </button>
      {:else}
        <ToggleSwitch
          checked={s.readingNotification.enabled}
          ariaLabel={t.readingNotifEnableLabel}
          onchange={(checked) => {
            onPatch((d) => (d.readingNotification.enabled = checked));
            if (!checked) readingNotificationStore.dismiss();
          }}
        />
      {/if}
    </SettingRow>

    <CollapsiblePanel
      open={s.readingNotification.enabled}
      contentClass="rn-sub-rows border-t"
      contentStyle="border-color: var(--divider);"
    >
      <SettingRow label={t.readingNotifPrivacyLabel} layout="row">
        <div
          use:springSegmentedPill={s.readingNotification.privacyMode}
          class="inset-field inline-grid grid-cols-3 rounded-[12px] p-1"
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
              class="seg-btn press-spring px-2.5 text-[11.5px] whitespace-nowrap"
              class:seg-btn-active={active}
            >
              <span class="truncate">{opt.label}</span>
            </button>
          {/each}
        </div>
      </SettingRow>
    </CollapsiblePanel>
  </SettingGroup>

  <SettingGroup id="settings-device" title={t.deviceIdentitySection}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("device")}
        disabled={resettingSection === "device"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.deviceCustomNameLabel} forId="settings-device-name" layout="row">
      <div class="flex w-36 items-center gap-1.5 sm:w-52">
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
      <div class="one-handed-inline-row flex min-h-[28px] flex-nowrap items-center gap-2">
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
          in:collapseReveal|local
          class="inset-field mt-3 flex items-center gap-2 px-3 py-2 text-[12px] font-medium"
          style="color: var(--text-muted);"
        >
          <Loader2 size={13} class="shrink-0 animate-spin" />
          <span>{t.releaseStatusChecking}</span>
        </div>
      {:else if appReleaseStore.release?.updateAvailable}
        <div
          in:collapseReveal|local
          class="inset-field mt-3 flex items-center gap-2 px-3 py-2 text-[12px] font-semibold"
          style="color: var(--text);"
        >
          <span>{t.releaseAvailableBanner(appReleaseStore.release.latestVersion)}</span>
        </div>
      {:else if appReleaseStore.checkStatus === "up_to_date" && appReleaseStore.statusMessage}
        <div
          in:collapseReveal|local
          class="inset-field mt-3 flex items-center gap-2 px-3 py-2 text-[12px] font-medium"
          style="color: var(--text);"
        >
          <CheckCircle2 size={13} class="shrink-0" />
          <span>{appReleaseStore.statusMessage}</span>
        </div>
      {:else if appReleaseStore.statusMessage && (appReleaseStore.checkStatus === "server_unavailable" || appReleaseStore.checkStatus === "invalid_metadata" || appReleaseStore.checkStatus === "rate_limited" || appReleaseStore.checkStatus === "network_error")}
        <div
          in:collapseReveal|local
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

<GlassDialog
  open={Boolean(pendingWarning)}
  onClose={() => {
    if (!applyingBackground) void handleWarningCancel();
  }}
>
  {#if warningSnapshot}
    <h2 class="text-[17px] font-bold" style="color: var(--text);">
      {t.bgWarningTitle}
    </h2>
    <p class="mt-2 text-[14px] leading-relaxed" style="color: var(--text-muted);">
      {t.bgWarningMessage}
    </p>
    <div class="mt-2.5 flex flex-wrap items-center gap-1.5">
      <span class="chip-neutral px-2.5 py-0.5 tabular-nums">
        {warningSnapshot.width}×{warningSnapshot.height}
      </span>
      {#if warningSnapshot.mediaKind === "video" && warningSnapshot.fps}
        <span class="chip-neutral px-2.5 py-0.5 tabular-nums">
          {Math.round(warningSnapshot.fps)} fps
        </span>
      {/if}
    </div>
    <div class="one-handed-dialog-actions mt-5 flex items-center justify-end gap-2">
      <button
        type="button"
        use:pressable
        disabled={applyingBackground}
        onclick={() => void handleWarningCancel()}
        class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px] disabled:opacity-45"
      >
        {t.cancel}
      </button>
      <button
        type="button"
        use:pressable
        disabled={applyingBackground}
        onclick={() => void handleWarningContinue()}
        class="btn-primary press-spring h-10 rounded-[12px] px-4 text-[13px] disabled:opacity-45"
      >
        {#if applyingBackground}
          <Loader2 size={14} class="animate-spin" />
        {:else}
          <span>{t.bgWarningContinue}</span>
        {/if}
      </button>
    </div>
  {/if}
</GlassDialog>

<BackgroundCropModal
  open={Boolean(pendingCrop)}
  stagingName={pendingCrop?.stagingName ?? null}
  {t}
  busy={applyingBackground}
  onCancel={() => void handleCropCancel()}
  onApply={(b64) => void handleCropApply(b64)}
/>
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
    min-width: 0;
    height: 44px;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 12px;
    background-color: var(--surface);
    color: var(--text);
    cursor: grab;
    touch-action: none;
    user-select: none;
  }

  .nav-dnd-item-dragging {
    position: relative;
    z-index: 2;
    cursor: grabbing;
    border-color: var(--text);
    background-color: var(--primary-fill);
    color: var(--primary-fg);
    box-shadow: 0 6px 16px rgba(0, 0, 0, 0.2);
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

  .seg-btn-icon {
    width: 36px;
    min-height: 32px;
    padding: 0;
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
    white-space: nowrap;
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

  :global(.rn-sub-rows > * + *) {
    border-top: 1px solid var(--divider);
  }
</style>
