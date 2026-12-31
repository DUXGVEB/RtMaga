<script lang="ts">
  import {
    AlertTriangle,
    Archive,
    BookOpen,
    Check,
    CheckCircle2,
    Compass,
    Download,
    Loader2,
    ShieldCheck,
    SlidersHorizontal,
    Upload,
    X,
  } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError } from "../api";
  import { getLocale } from "../i18n";
  import { adaptiveOverlay, backdropFade, collapseReveal, createOverlayGuard, pressable } from "../motion";
  import CollapsiblePanel from "./CollapsiblePanel.svelte";
  import { bodyPortal } from "../portal";
  import { deviceEnv } from "../stores/deviceEnv.svelte";
  import { libraryCache } from "../stores/libraryCache.svelte";
  import { notificationsStore } from "../stores/notifications.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type {
    BackupBlockSelection,
    BackupImportMode,
    BackupPreviewView,
    BackupProgressEvent,
  } from "../types";

  let {
    onImported,
  }: {
    onImported?: () => void;
  } = $props();

  let selection = $state<BackupBlockSelection>({
    manga: true,
    trackers: true,
    prefs: true,
  });

  let exporting = $state(false);
  let pickingImport = $state(false);
  let importing = $state(false);
  let progress = $state<BackupProgressEvent | null>(null);

  let preview = $state<BackupPreviewView | null>(null);
  let importMode = $state<BackupImportMode>("smart_merge");
  const modalGuard = createOverlayGuard(180);

  const t = $derived(settingsStore.t);
  const locale = $derived(getLocale(settingsStore.value.language));
  const anySelected = $derived(selection.manga || selection.trackers || selection.prefs);
  const busy = $derived(exporting || pickingImport || importing);

  onMount(() => {
    const unregisterBack = router.registerBackInterceptor(() => {
      if (preview && !importing) {
        void closePreview();
        return true;
      }
      return false;
    });
    return () => {
      unregisterBack();
    };
  });

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function formatTimestamp(ms: number): string {
    if (!Number.isFinite(ms) || ms <= 0) return "—";
    try {
      return new Intl.DateTimeFormat(locale, {
        dateStyle: "medium",
        timeStyle: "short",
      }).format(new Date(ms));
    } catch {
      return new Date(ms).toLocaleString(locale);
    }
  }

  async function handleExport() {
    if (busy) return;
    if (!anySelected) {
      toasts.push(t.rtmagaBackupSelectBlockWarn, "info", 2200);
      return;
    }
    exporting = true;
    progress = { stage: "starting", percent: 5, current: 0, total: 100, detail: t.rtmagaBackupExportingBtn };
    try {
      const res = await api.rtmagaBackupExport({ ...selection }, (ev) => {
        progress = ev;
      });
      if (!res.cancelled && res.saved) {
        toasts.push(
          t.rtmagaBackupExportedToast(res.fileName, formatBytes(res.fileSizeBytes)),
          "success",
          3600
        );
      }
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error", 4200);
    } finally {
      exporting = false;
      progress = null;
    }
  }

  async function handlePickImport() {
    if (busy || !modalGuard.canAct()) return;
    pickingImport = true;
    try {
      const picked = await api.rtmagaBackupPickPreview();
      if (picked) {
        modalGuard.lock();
        importMode = "smart_merge";
        preview = picked;
      }
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error", 4500);
    } finally {
      pickingImport = false;
    }
  }

  async function closePreview() {
    if (importing || !preview) return;
    const snap = preview;
    preview = null;
    if (snap.isTempFile) {
      void api.rtmagaBackupDiscardTemp(snap.filePath).catch(() => {});
    }
  }

  async function confirmImport() {
    if (!preview || importing) return;
    const snap = preview;
    importing = true;
    progress = { stage: "validating", percent: 10, current: 0, total: 100, detail: t.rtmagaBackupImportingBtn };
    try {
      const report = await api.rtmagaBackupImport(
        snap.filePath,
        importMode,
        snap.isTempFile,
        (ev) => {
          progress = ev;
        }
      );
      preview = null;
      libraryCache.invalidate();
      void notificationsStore.refresh();
      if (report.restoredPrefs) {
        await settingsStore.init();
      }
      onImported?.();
      toasts.push(
        t.rtmagaBackupImportedToast(report.addedManga, report.mergedManga, report.mergedChapters),
        "success",
        4200
      );
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      const kind =
        typeof err === "object" && err !== null && "kind" in err
          ? String((err as { kind?: unknown }).kind ?? "")
          : "";
      if (
        kind === "corrupted_data" ||
        kind === "unsupported_format" ||
        kind === "encrypted_archive" ||
        kind === "not_found"
      ) {
        preview = null;
      }
      toasts.push(f.detail || f.title, "error", 4500);
    } finally {
      importing = false;
      progress = null;
    }
  }
</script><section
  id="settings-rtmaga-backup"
  class="card-surface flex flex-col gap-3.5 p-4 sm:p-5"
>
  <div class="flex flex-wrap items-start justify-between gap-3">
    <div class="flex min-w-0 items-start gap-2.5">
      <span
        class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl"
        style="background-color: var(--accent-soft); color: var(--accent);"
      >
        <Archive size={15} />
      </span>
      <div class="min-w-0">
        <h2 class="text-sm font-semibold">{t.rtmagaBackupTitle}</h2>
      </div>
    </div>
  </div>

  <div class="grid grid-cols-3 gap-1.5">
    <label
      class="flex cursor-pointer items-center justify-center gap-1.5 rounded-xl border px-2 py-2.5 transition-colors"
      style="border-color: {selection.manga
        ? 'var(--accent)'
        : 'var(--border)'}; background-color: {selection.manga
        ? 'var(--accent-soft)'
        : 'var(--surface-subtle)'};"
    >
      <input
        type="checkbox"
        bind:checked={selection.manga}
        disabled={busy}
        class="h-4 w-4 shrink-0 accent-[var(--accent)]"
      />
      <div class="flex min-w-0 items-center gap-1 text-xs font-semibold">
        <BookOpen size={13} class="shrink-0" style="color: var(--accent);" />
        <span class="truncate">{t.rtmagaBackupBlockManga}</span>
      </div>
    </label>

    <label
      class="flex cursor-pointer items-center justify-center gap-1.5 rounded-xl border px-2 py-2.5 transition-colors"
      style="border-color: {selection.trackers
        ? 'var(--accent)'
        : 'var(--border)'}; background-color: {selection.trackers
        ? 'var(--accent-soft)'
        : 'var(--surface-subtle)'};"
    >
      <input
        type="checkbox"
        bind:checked={selection.trackers}
        disabled={busy}
        class="h-4 w-4 shrink-0 accent-[var(--accent)]"
      />
      <div class="flex min-w-0 items-center gap-1 text-xs font-semibold">
        <Compass size={13} class="shrink-0" style="color: var(--accent);" />
        <span class="truncate">{t.rtmagaBackupBlockTrackers}</span>
      </div>
    </label>

    <label
      class="flex cursor-pointer items-center justify-center gap-1.5 rounded-xl border px-2 py-2.5 transition-colors"
      style="border-color: {selection.prefs
        ? 'var(--accent)'
        : 'var(--border)'}; background-color: {selection.prefs
        ? 'var(--accent-soft)'
        : 'var(--surface-subtle)'};"
    >
      <input
        type="checkbox"
        bind:checked={selection.prefs}
        disabled={busy}
        class="h-4 w-4 shrink-0 accent-[var(--accent)]"
      />
      <div class="flex min-w-0 items-center gap-1 text-xs font-semibold">
        <SlidersHorizontal size={13} class="shrink-0" style="color: var(--accent);" />
        <span class="truncate">{t.rtmagaBackupBlockPrefs}</span>
      </div>
    </label>
  </div>

  {#if progress}
    <div
      in:collapseReveal|local
      class="flex flex-col gap-1.5 rounded-xl border px-3 py-2.5 text-xs"
      style="border-color: var(--border); background-color: var(--surface-subtle);"
    >
      <div class="flex items-center justify-between gap-2">
        <span class="inline-flex min-w-0 items-center gap-1.5 font-medium">
          <Loader2 size={13} class="shrink-0 animate-spin" style="color: var(--accent);" />
          <span class="truncate">{progress.detail}</span>
        </span>
        <span class="shrink-0 font-mono text-[11px] tabular-nums" style="color: var(--text-muted);">
          {progress.percent}%
        </span>
      </div>
      <div class="h-1.5 w-full overflow-hidden rounded-full" style="background-color: var(--border);">
        <div
          class="h-full w-full origin-left rounded-full transition-transform duration-150 ease-out"
          style="transform: scaleX({Math.max(0.04, Math.min(1, progress.percent / 100))}); background-color: var(--accent);"
        ></div>
      </div>
    </div>
  {/if}

  <div class="flex flex-wrap items-center gap-2">
    <button
      type="button"
      use:pressable
      onclick={handleExport}
      disabled={busy || !anySelected}
      class="btn-primary press-spring h-11 flex-1 rounded-[12px] px-4 text-[13px] disabled:opacity-45 sm:flex-initial"
    >
      {#if exporting}
        <Loader2 size={14} class="animate-spin" />
        <span>{t.rtmagaBackupExportingBtn}</span>
      {:else}
        <Download size={14} />
        <span>{t.rtmagaBackupExportBtn}</span>
      {/if}
    </button>

    <button
      type="button"
      use:pressable
      onclick={handlePickImport}
      disabled={busy}
      class="btn-secondary press-spring h-11 flex-1 rounded-[12px] px-4 text-[13px] disabled:opacity-45 sm:flex-initial"
    >
      {#if pickingImport}
        <Loader2 size={14} class="animate-spin" />
        <span>{t.rtmagaBackupImportingBtn}</span>
      {:else}
        <Upload size={14} />
        <span>{t.rtmagaBackupImportBtn}</span>
      {/if}
    </button>
  </div>
</section>

{#if preview}
  <div
    use:bodyPortal={{ zIndex: 65 }}
    class="fixed inset-0 z-50 flex items-end justify-center p-0 sm:items-center sm:p-4"
    style="padding-top: max(1rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    role="dialog"
    aria-modal="true"
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local
      onclick={() => void closePreview()}
      class="modal-backdrop fixed inset-0"
    ></div>

    <div
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      class="glass-sheet relative z-10 flex max-h-[88dvh] w-full max-w-lg flex-col gap-4 overflow-y-auto overscroll-contain p-5"
      style="padding-bottom: max(1.25rem, var(--safe-bottom));"
    >
      <div class="sheet-grabber -mt-2" aria-hidden="true"></div>

      <div class="flex items-start justify-between gap-3">
        <div class="flex min-w-0 items-start gap-2.5">
          <span class="icon-tile h-10 w-10">
            <Archive size={18} />
          </span>
          <div class="min-w-0">
            <h3 class="text-[16px] font-bold" style="color: var(--text);">
              {t.rtmagaBackupPreviewTitle}
            </h3>
            <div class="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px]" style="color: var(--text-muted);">
              <span class="truncate font-mono">{preview.fileName}</span>
              <span class="chip-neutral px-2 py-0.5 text-[10px]">
                <ShieldCheck size={11} />
                {t.rtmagaBackupChecksumVerified} · {preview.checksumHex}
              </span>
            </div>
          </div>
        </div>
        <button
          type="button"
          disabled={importing}
          onclick={() => void closePreview()}
          class="gpu-press flex h-9 w-9 shrink-0 items-center justify-center rounded-full disabled:opacity-40"
          style="background-color: var(--chip-bg); color: var(--text);"
          aria-label={t.cancel}
        >
          <X size={16} />
        </button>
      </div>

      <div class="grid grid-cols-3 gap-2">
        <div class="inset-field px-3 py-2 text-center">
          <div class="text-[16px] font-bold tabular-nums">{preview.mangaCount}</div>
          <div class="text-[11px]" style="color: var(--text-muted);">{t.rtmagaBackupStatManga}</div>
        </div>
        <div class="inset-field px-3 py-2 text-center">
          <div class="text-[16px] font-bold tabular-nums">{preview.interactedChapterCount}</div>
          <div class="text-[11px]" style="color: var(--text-muted);">{t.rtmagaBackupStatChapters}</div>
        </div>
        <div class="inset-field px-3 py-2 text-center">
          <div class="text-[16px] font-bold tabular-nums">{preview.trackerCount}</div>
          <div class="text-[11px]" style="color: var(--text-muted);">{t.rtmagaBackupStatSources}</div>
        </div>
      </div>

      <div class="inset-field flex flex-col gap-1.5 px-3.5 py-2.5 text-[12px]">
        <div class="flex items-center justify-between gap-2">
          <span style="color: var(--text-muted);">{t.rtmagaBackupCreatedAtLabel}</span>
          <span class="font-semibold">{formatTimestamp(preview.timestampMs)}</span>
        </div>
        <div class="flex items-center justify-between gap-2">
          <span style="color: var(--text-muted);">{t.rtmagaBackupDeviceLabel}</span>
          <span class="truncate font-semibold">
            {preview.deviceName || "—"} · v{preview.appVersion} ({t.rtmagaBackupFormatVersion(preview.formatVersion)})
          </span>
        </div>
        <div class="flex items-center justify-between gap-2">
          <span style="color: var(--text-muted);">{t.rtmagaBackupArchiveSizeLabel}</span>
          <span class="font-mono text-[11px] font-semibold">
            {formatBytes(preview.fileSizeBytes)} ({t.rtmagaBackupUncompressedSize(formatBytes(preview.uncompressedBytes))})
          </span>
        </div>
        <div class="flex items-center justify-between gap-2 pt-0.5">
          <span style="color: var(--text-muted);">{t.rtmagaBackupBlockPrefs}</span>
          <span
            class="inline-flex items-center gap-1 font-semibold"
            style="color: {preview.hasPrefs ? 'var(--text)' : 'var(--text-muted)'};"
          >
            {#if preview.hasPrefs}
              <CheckCircle2 size={12} />
              <span>{t.rtmagaBackupStatPrefsIncluded}</span>
            {:else}
              <span>{t.rtmagaBackupStatPrefsOmitted}</span>
            {/if}
          </span>
        </div>
      </div>

      <div class="flex flex-col gap-2">
        <div class="text-[12.5px] font-bold" style="color: var(--text);">{t.rtmagaBackupModeHeading}</div>
        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <button
            type="button"
            disabled={importing}
            onclick={() => (importMode = "smart_merge")}
            class="gpu-press flex items-center justify-between gap-2 rounded-[12px] border px-3 py-2.5 text-left"
            style={importMode === "smart_merge"
              ? "border-color: var(--primary-fill); background-color: var(--primary-fill); color: var(--primary-fg);"
              : "border-color: var(--border); background-color: var(--surface-inset); color: var(--text);"}
          >
            <span class="text-[12.5px] font-semibold">{t.rtmagaBackupModeSmartMerge}</span>
            {#if importMode === "smart_merge"}
              <Check size={13} />
            {/if}
          </button>

          <button
            type="button"
            disabled={importing}
            onclick={() => (importMode = "overwrite")}
            class="gpu-press flex items-center justify-between gap-2 rounded-[12px] border px-3 py-2.5 text-left"
            style={importMode === "overwrite"
              ? "border-color: var(--text); background-color: var(--surface-inset); color: var(--red-text);"
              : "border-color: var(--border); background-color: var(--surface-inset); color: var(--text);"}
          >
            <span class="text-[12.5px] font-semibold">{t.rtmagaBackupModeOverwrite}</span>
            {#if importMode === "overwrite"}
              <Check size={13} />
            {/if}
          </button>
        </div>

        <CollapsiblePanel open={importMode === "overwrite"}>
          <div
            class="inset-field flex items-start gap-2 px-3 py-2 text-[11.5px] font-medium"
            style="color: var(--red-text);"
          >
            <AlertTriangle size={14} class="mt-0.5 shrink-0" />
            <span>{t.rtmagaBackupOverwriteWarning}</span>
          </div>
        </CollapsiblePanel>
      </div>

      {#if importing && progress}
        <div in:collapseReveal|local class="inset-field flex flex-col gap-1.5 px-3 py-2 text-[12px]">
          <div class="flex items-center justify-between gap-2">
            <span class="truncate font-medium">{progress.detail}</span>
            <span class="font-mono text-[11px] tabular-nums">{progress.percent}%</span>
          </div>
          <div class="h-1.5 w-full overflow-hidden rounded-full" style="background-color: var(--icon-tile);">
            <div
              class="h-full w-full origin-left rounded-full transition-transform duration-150"
              style="transform: scaleX({Math.max(0.05, Math.min(1, progress.percent / 100))}); background-color: var(--primary-fill);"
            ></div>
          </div>
        </div>
      {/if}

      <div class="flex items-center justify-end gap-2 pt-1">
        <button
          type="button"
          disabled={importing}
          onclick={() => void closePreview()}
          class="btn-secondary gpu-press h-10 rounded-[12px] px-4 text-[13px] disabled:opacity-45"
        >
          {t.cancel}
        </button>
        <button
          type="button"
          disabled={importing}
          onclick={confirmImport}
          class="{importMode === 'overwrite'
            ? 'btn-destructive-text'
            : 'btn-primary'} gpu-press h-10 rounded-[12px] px-4 text-[13px] disabled:opacity-45"
        >
          {#if importing}
            <Loader2 size={13} class="animate-spin" />
            <span>{t.rtmagaBackupImportingBtn}</span>
          {:else}
            <Upload size={13} />
            <span>{t.rtmagaBackupConfirmImportBtn}</span>
          {/if}
        </button>
      </div>
    </div>
  </div>
{/if}
