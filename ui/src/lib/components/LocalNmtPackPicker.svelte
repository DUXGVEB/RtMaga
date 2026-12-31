<script lang="ts">
  import { AlertTriangle, Check, Download, Loader2, Trash2, X } from "lucide-svelte";
  import {
    AI_OFFLINE_NMT_PACKS,
    assessLocalNmtDeviceFit,
    formatBytesCompact,
    normalizeLocalNmtPackId,
    type LocalNmtPackOption,
  } from "../aiTranslateHelpers";
  import { formatAppError } from "../api";
  import {
    isBatterySaverActive,
    isLocalNmtPackBlockedByBatterySaver,
  } from "../batterySaver";
  import type { FullDictionary } from "../i18n";
  import { pressable } from "../motion";
  import { aiTranslateStore } from "../stores/aiTranslate.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { Language, LocalNmtPackId, ModelDownloadNetwork } from "../types";

  interface Props {
    selectedModel: LocalNmtPackId | string;
    downloadNetwork: ModelDownloadNetwork;
    language: Language;
    t: FullDictionary;
    compact?: boolean;
    onSelectModel: (packId: LocalNmtPackId) => void | Promise<void>;
    onChangeNetwork: (net: ModelDownloadNetwork) => void | Promise<void>;
    onPackReady?: (packId: LocalNmtPackId) => void;
  }

  let {
    selectedModel,
    downloadNetwork,
    language,
    t,
    compact = false,
    onSelectModel,
    onChangeNetwork,
    onPackReady,
  }: Props = $props();

  let busyActionPack = $state<LocalNmtPackId | null>(null);

  const activePackId = $derived(normalizeLocalNmtPackId(selectedModel));
  const batterySaverOn = $derived(isBatterySaverActive(settingsStore.value.accessibility.batterySaver));
  const installedPacks = $derived(aiTranslateStore.downloadedNmtPacks ?? []);
  const downloadingPack = $derived(aiTranslateStore.downloadingNmtPackId);
  const phase = $derived(aiTranslateStore.nmtDownloadPhase);
  const progressPct = $derived(aiTranslateStore.nmtDownloadProgress);
  const downloadedBytes = $derived(aiTranslateStore.nmtDownloadedBytes);
  const totalBytes = $derived(aiTranslateStore.nmtTotalBytes);
  const downloadError = $derived(aiTranslateStore.nmtDownloadError);
  const ramMb = $derived(aiTranslateStore.deviceTotalRamMb);
  const storageMb = $derived(aiTranslateStore.availableStorageMb);

  async function handleDownload(packId: LocalNmtPackId) {
    if (busyActionPack !== null || downloadingPack !== null) return;
    busyActionPack = packId;
    try {
      await aiTranslateStore.startNmtPackDownload(packId, (doneId) => {
        const resolvedId = normalizeLocalNmtPackId(doneId);
        void Promise.resolve(onSelectModel(resolvedId)).finally(() => {
          onPackReady?.(resolvedId);
        });
      });
    } catch (err) {
      toasts.push(formatAppError(err, language).detail, "error", 3600);
    } finally {
      busyActionPack = null;
    }
  }

  async function handleCancel(packId: LocalNmtPackId) {
    if (busyActionPack !== null) return;
    busyActionPack = packId;
    try {
      await aiTranslateStore.cancelNmtPackDownload(packId);
    } catch (err) {
      toasts.push(formatAppError(err, language).detail, "error", 3200);
    } finally {
      busyActionPack = null;
    }
  }

  async function handleDelete(packId: LocalNmtPackId) {
    if (busyActionPack !== null) return;
    busyActionPack = packId;
    try {
      const status = await aiTranslateStore.deleteNmtPack(packId);
      if (activePackId === packId && status.downloadedPacks.length > 0) {
        await onSelectModel(normalizeLocalNmtPackId(status.downloadedPacks[0]));
      }
    } catch (err) {
      toasts.push(formatAppError(err, language).detail, "error", 3200);
    } finally {
      busyActionPack = null;
    }
  }

  function formatRamGb(mb: number): string {
    return `${(mb / 1024).toFixed(1)} GB`;
  }

  function formatFreeGb(mb: number): string {
    return `${(mb / 1024).toFixed(1)} GB`;
  }

  function tierLabel(pack: LocalNmtPackOption): string {
    if (pack.tier === "fast") return t.aiNmtPackFastBadge;
    return pack.tier === "balanced" ? t.aiNmtPackBalancedBadge : t.aiNmtPackAccurateBadge;
  }
</script>

<div class="flex flex-col gap-2">
  <div class="flex items-center justify-between gap-2">
    <span
      class={compact ? "text-[11.5px] font-bold" : "text-[13px] font-bold"}
      style="color: var(--text);"
    >
      {t.aiOfflinePacksTitle}
    </span>
    <select
      value={downloadNetwork}
      onchange={(e) => void onChangeNetwork(e.currentTarget.value as ModelDownloadNetwork)}
      aria-label={t.aiDownloadNetworkLabel}
      class={compact
        ? "h-7 rounded-[8px] border px-2 text-[11px] font-semibold outline-none"
        : "setting-select w-auto max-w-[170px] text-[12px]"}
      style={compact
        ? "background-color: var(--surface); border-color: var(--border); color: var(--text);"
        : undefined}
    >
      <option value="wifi_only">{t.aiDownloadWifiOnly}</option>
      <option value="any_network">{t.aiDownloadAnyNetwork}</option>
    </select>
  </div>

  <div class={compact ? "text-[11px]" : "text-[11.5px]"} style="color: var(--text-muted);">
    {t.aiOfflinePacksHint}
  </div>

  {#if ramMb > 0 || storageMb > 0}
    <div class="text-[11px] font-medium" style="color: var(--text-muted);">
      {t.aiNmtPackDeviceSpec(formatRamGb(ramMb), formatFreeGb(storageMb))}
    </div>
  {/if}

  {#if phase === "error" && downloadError && downloadingPack === null}
    <div class="flex items-center gap-1.5 text-[11px] font-medium" style="color: #dc2626;">
      <AlertTriangle size={12} class="shrink-0" />
      <span>{formatAppError({ kind: "internal", message: downloadError }, language).detail}</span>
    </div>
  {/if}

  {#if batterySaverOn}
    <div
      class="rounded-[10px] border px-2.5 py-1.5 text-[11px] font-medium"
      style="background-color: var(--surface-inset); border-color: var(--divider); color: var(--text-muted);"
    >
      {t.a11yBatterySaverAiLockedHint}
    </div>
  {/if}

  <div class="flex flex-col gap-2">
    {#each AI_OFFLINE_NMT_PACKS as pack (pack.id)}
      {@const installed = installedPacks.includes(pack.id)}
      {@const isSelected = activePackId === pack.id}
      {@const isDownloading = downloadingPack === pack.id}
      {@const lockedByBatterySaver =
        batterySaverOn && isLocalNmtPackBlockedByBatterySaver(pack.id)}
      {@const fit = assessLocalNmtDeviceFit(pack, ramMb, storageMb, installed)}
      <div
        class="flex flex-col gap-1.5 rounded-[11px] border p-2.5"
        style="background-color: var(--surface); border-color: {isSelected && installed && !lockedByBatterySaver
          ? '#16a34a'
          : isSelected && !lockedByBatterySaver
            ? 'var(--accent)'
            : 'var(--border)'};{lockedByBatterySaver ? ' opacity: 0.45; filter: grayscale(1);' : ''}"
      >
        <div class="flex items-start justify-between gap-2">
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-1.5">
              <span class="text-[12.5px] font-bold" style="color: var(--text);">
                {pack.label}
              </span>
              <span
                class="rounded-full px-1.5 py-0.5 text-[10px] font-semibold"
                style="background-color: var(--surface-inset); color: var(--text-muted);"
              >
                {pack.quantLabel}
              </span>
              <span
                class="rounded-full px-1.5 py-0.5 text-[10px] font-semibold"
                style="background-color: var(--surface-inset); color: var(--accent);"
              >
                {tierLabel(pack)}
              </span>
              {#if installed && isSelected}
                <span
                  class="flex items-center gap-0.5 rounded-full px-1.5 py-0.5 text-[10px] font-semibold"
                  style="background-color: rgba(22, 163, 74, 0.14); color: #16a34a;"
                >
                  <Check size={10} />
                  <span>{t.aiNmtPackActiveBadge}</span>
                </span>
              {/if}
            </div>

            <div class="mt-0.5 text-[11px]" style="color: var(--text-muted);">
              {t.aiNmtPackSpecLine(
                pack.downloadSizeLabel,
                pack.recommendedRamGb,
                pack.recommendedStorageGb
              )}
            </div>

            {#if fit === "low_ram"}
              <div
                class="mt-0.5 flex items-center gap-1 text-[10.5px] font-medium"
                style="color: #d97706;"
              >
                <AlertTriangle size={11} class="shrink-0" />
                <span>{t.aiNmtPackLowRamWarn(pack.recommendedRamGb)}</span>
              </div>
            {:else if fit === "low_storage"}
              <div
                class="mt-0.5 flex items-center gap-1 text-[10.5px] font-medium"
                style="color: #d97706;"
              >
                <AlertTriangle size={11} class="shrink-0" />
                <span>{t.aiNmtPackLowStorageWarn(pack.recommendedStorageGb)}</span>
              </div>
            {/if}
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            {#if isDownloading}
              <button
                type="button"
                use:pressable
                disabled={busyActionPack !== null}
                onclick={() => void handleCancel(pack.id)}
                class="press-spring flex h-8 items-center gap-1 rounded-[9px] border px-2.5 text-[11.5px] font-semibold disabled:opacity-45"
                style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
              >
                <X size={12} />
                <span>{t.aiNmtPackCancelBtn}</span>
              </button>
            {:else if installed}
              {#if !isSelected}
                <button
                  type="button"
                  use:pressable
                  disabled={busyActionPack !== null || lockedByBatterySaver}
                  onclick={() => {
                    if (lockedByBatterySaver) return;
                    void onSelectModel(pack.id);
                  }}
                  class="btn-primary press-spring flex h-8 items-center gap-1 rounded-[9px] px-2.5 text-[11.5px] font-semibold disabled:opacity-45"
                >
                  <Check size={12} />
                  <span>{t.aiNmtPackUseBtn}</span>
                </button>
              {/if}
              <button
                type="button"
                use:pressable
                disabled={busyActionPack !== null || downloadingPack !== null}
                onclick={() => void handleDelete(pack.id)}
                aria-label={t.aiDeletePackBtn}
                title={t.aiDeletePackBtn}
                class="press-spring flex h-8 w-8 items-center justify-center rounded-[9px] border disabled:opacity-45"
                style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
              >
                {#if busyActionPack === pack.id}
                  <Loader2 size={12} class="animate-spin" />
                {:else}
                  <Trash2 size={12} />
                {/if}
              </button>
            {:else}
              <button
                type="button"
                use:pressable
                disabled={busyActionPack !== null || downloadingPack !== null || lockedByBatterySaver}
                onclick={() => {
                  if (lockedByBatterySaver) return;
                  void handleDownload(pack.id);
                }}
                class="btn-primary press-spring flex h-8 items-center gap-1 rounded-[9px] px-2.5 text-[11.5px] font-semibold disabled:opacity-45"
              >
                {#if busyActionPack === pack.id}
                  <Loader2 size={12} class="animate-spin" />
                {:else}
                  <Download size={12} />
                {/if}
                <span>{t.aiDownloadPackBtn}</span>
              </button>
            {/if}
          </div>
        </div>

        {#if isDownloading}
          <div class="flex flex-col gap-1 pt-0.5">
            <div
              class="h-1.5 w-full overflow-hidden rounded-full"
              style="background-color: var(--surface-inset);"
            >
              <div
                class="h-full rounded-full transition-all duration-300"
                style="width: {Math.max(2, Math.min(100, progressPct))}%; background-color: var(--accent);"
              ></div>
            </div>
            <div
              class="flex items-center justify-between text-[10.5px] font-medium"
              style="color: var(--text-muted);"
            >
              <span>
                {#if phase === "verifying"}
                  {t.aiNmtPackVerifying}
                {:else}
                  {formatBytesCompact(downloadedBytes)} / {formatBytesCompact(totalBytes)}
                {/if}
              </span>
              <span>{progressPct}%</span>
            </div>
          </div>
        {/if}
      </div>
    {/each}
  </div>
</div>
