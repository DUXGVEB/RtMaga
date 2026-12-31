<script lang="ts">
  import { BatteryCharging, Bell, Check } from "lucide-svelte";
  import { api } from "../api";
  import { pressable } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import type { BackgroundPermissionsStatus } from "../types";
  import GlassDialog from "./GlassDialog.svelte";

  interface Props {
    open: boolean;
    status: BackgroundPermissionsStatus;
    onRefresh: () => Promise<void>;
    onDismiss: () => void;
  }

  let { open, status, onRefresh, onDismiss }: Props = $props();

  const t = $derived(settingsStore.t);
  let busyNotif = $state(false);
  let busyBattery = $state(false);

  $effect(() => {
    if (!open) return;
    const handleResumeRefresh = () => {
      if (typeof document !== "undefined" && document.hidden) return;
      void onRefresh();
    };
    window.addEventListener("rtmaga:permissions-changed", handleResumeRefresh);
    window.addEventListener("focus", handleResumeRefresh);
    document.addEventListener("visibilitychange", handleResumeRefresh);
    return () => {
      window.removeEventListener("rtmaga:permissions-changed", handleResumeRefresh);
      window.removeEventListener("focus", handleResumeRefresh);
      document.removeEventListener("visibilitychange", handleResumeRefresh);
    };
  });

  async function handleEnableNotifications() {
    if (busyNotif) return;
    busyNotif = true;
    try {
      await api.requestNotificationPermission();
      await onRefresh();
    } catch {
    } finally {
      busyNotif = false;
    }
  }

  async function handleEnableBackground() {
    if (busyBattery) return;
    busyBattery = true;
    try {
      await api.openBatteryOptimizationSettings();
      window.setTimeout(() => {
        void onRefresh();
      }, 600);
    } catch {
    } finally {
      busyBattery = false;
    }
  }
</script>

<GlassDialog {open} onClose={onDismiss}>
  <h2 class="text-[16px] font-bold" style="color: var(--text);">
    {t.bgPermModalTitle}
  </h2>
  <p class="mt-2 text-[13px] leading-relaxed" style="color: var(--text-muted);">
    {t.bgPermModalDesc}
  </p>

  <div class="mt-4 flex flex-col gap-2.5">
    <div
      class="flex items-center justify-between gap-3 rounded-[14px] border px-3.5 py-3"
      style="background-color: var(--surface-inset); border-color: var(--divider);"
    >
      <div class="flex min-w-0 items-center gap-2.5">
        <Bell size={16} style="color: var(--text);" />
        <span class="truncate text-[13.5px] font-semibold" style="color: var(--text);">
          {t.bgPermNotifTitle}
        </span>
      </div>
      {#if status.notificationsGranted}
        <span
          class="inline-flex shrink-0 items-center gap-1 rounded-full px-2.5 py-1 text-[11px] font-bold"
          style="background-color: rgba(22, 163, 74, 0.14); color: #16a34a;"
        >
          <Check size={12} />
          {t.bgPermEnabledBadge}
        </span>
      {:else}
        <button
          type="button"
          use:pressable
          disabled={busyNotif}
          onclick={() => void handleEnableNotifications()}
          class="btn-primary press-spring h-8 shrink-0 rounded-[10px] px-3 text-[12px] font-bold"
        >
          {t.bgPermEnableBtn}
        </button>
      {/if}
    </div>

    <div
      class="flex items-center justify-between gap-3 rounded-[14px] border px-3.5 py-3"
      style="background-color: var(--surface-inset); border-color: var(--divider);"
    >
      <div class="flex min-w-0 items-center gap-2.5">
        <BatteryCharging size={16} style="color: var(--text);" />
        <span class="truncate text-[13.5px] font-semibold" style="color: var(--text);">
          {t.bgPermBatteryTitle}
        </span>
      </div>
      {#if status.ignoringBatteryOptimizations}
        <span
          class="inline-flex shrink-0 items-center gap-1 rounded-full px-2.5 py-1 text-[11px] font-bold"
          style="background-color: rgba(22, 163, 74, 0.14); color: #16a34a;"
        >
          <Check size={12} />
          {t.bgPermEnabledBadge}
        </span>
      {:else}
        <button
          type="button"
          use:pressable
          disabled={busyBattery}
          onclick={() => void handleEnableBackground()}
          class="btn-primary press-spring h-8 shrink-0 rounded-[10px] px-3 text-[12px] font-bold"
        >
          {t.bgPermEnableBtn}
        </button>
      {/if}
    </div>
  </div>

  <div class="mt-5 flex justify-end gap-2">
    <button
      type="button"
      use:pressable
      onclick={onDismiss}
      class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px]"
    >
      {status.notificationsGranted && status.ignoringBatteryOptimizations
        ? t.bgPermDoneBtn
        : t.bgPermSkipBtn}
    </button>
  </div>
</GlassDialog>
