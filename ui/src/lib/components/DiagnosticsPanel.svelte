<script lang="ts">
  import {
    AlertCircle,
    Check,
    CheckCircle2,
    ChevronRight,
    Copy,
    Download,
    RefreshCw,
    Terminal,
    Trash2,
  } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError } from "../api";
  import { groupDiagnosticLogs } from "../diagnosticsGrouping";
  import { badgePop, collapseReveal, pressable, viewReveal } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { DiagnosticLogEntry, SavedDiagnosticFile } from "../types";
  import CollapsiblePanel from "./CollapsiblePanel.svelte";

  let logs = $state<DiagnosticLogEntry[]>([]);
  let visibleCount = $state(10);
  let loading = $state(false);
  let exporting = $state(false);
  let clearing = $state(false);
  let expandedIds = $state<Record<number, boolean>>({});
  let savedFile = $state<SavedDiagnosticFile | null>(null);
  let exportError = $state<string | null>(null);
  let copiedPath = $state(false);

  const t = $derived(settingsStore.t);
  const groupedLogs = $derived(groupDiagnosticLogs(logs));

  async function loadLogs() {
    loading = true;
    try {
      logs = await api.listDiagnosticLogs(100);
      visibleCount = 10;
    } catch {
      logs = [];
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void loadLogs();
  });

  function toggleExpanded(id: number) {
    expandedIds = { ...expandedIds, [id]: !expandedIds[id] };
  }

  function formatTimestamp(unixSecs: number): string {
    return new Date(unixSecs * 1000).toLocaleString(settingsStore.locale, {
      month: "short",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  }

  function formatSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    return `${(bytes / 1024).toFixed(1)} KB`;
  }

  function isErrorLevel(level: string): boolean {
    return level === "panic" || level === "error" || level === "crash";
  }

  async function copyLogs() {
    exporting = true;
    try {
      const payload = await api.exportDiagnosticLogs();
      await navigator.clipboard.writeText(payload);
      toasts.push(t.diagnosticsCopied, "success", 2200);
    } catch {
      toasts.push(t.diagnosticsExportFailed, "error");
    } finally {
      exporting = false;
    }
  }

  async function saveLogsToFile() {
    exporting = true;
    exportError = null;
    copiedPath = false;
    try {
      const result = await api.saveDiagnosticLogsFile();
      savedFile = result;
      toasts.push(t.diagnosticsExported, "success", 2800);
    } catch (err) {
      savedFile = null;
      const formatted = formatAppError(err, settingsStore.value.language);
      const msg = t.diagnosticsSaveFailed(formatted.detail || formatted.title);
      exportError = msg;
      toasts.push(msg, "error", 4000);
    } finally {
      exporting = false;
    }
  }

  async function copySavedPath() {
    if (!savedFile) return;
    try {
      await navigator.clipboard.writeText(savedFile.path);
      copiedPath = true;
      toasts.push(t.diagnosticsPathCopied, "success", 2200);
      window.setTimeout(() => {
        copiedPath = false;
      }, 2200);
    } catch {
      toasts.push(t.clipboardPermissionError, "info", 2800);
    }
  }

  async function clearLogs() {
    clearing = true;
    try {
      await api.clearDiagnosticLogs();
      logs = [];
      expandedIds = {};
      toasts.push(t.diagnosticsCleared, "info", 2000);
    } catch {
      toasts.push(t.diagnosticsExportFailed, "error");
    } finally {
      clearing = false;
    }
  }
</script><div class="flex flex-col gap-3">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-center gap-2 text-[12px]" style="color: var(--text-muted);">
      <Terminal size={14} style="color: var(--text);" />
      <span>{t.diagnosticsCount(groupedLogs.length)}</span>
    </div>

    <div class="flex shrink-0 items-center gap-1.5">
      <button
        type="button"
        use:pressable
        onclick={loadLogs}
        disabled={loading}
        aria-label={t.diagnosticsRefreshBtn}
        title={t.diagnosticsRefreshBtn}
        class="btn-secondary press-spring h-8 w-8 rounded-[10px]"
      >
        <RefreshCw size={13} class={loading ? "animate-spin" : ""} />
      </button>
      <button
        type="button"
        use:pressable
        onclick={copyLogs}
        disabled={exporting}
        aria-label={t.diagnosticsCopyBtn}
        title={t.diagnosticsCopyBtn}
        class="btn-secondary press-spring h-8 w-8 rounded-[10px]"
      >
        <Copy size={13} />
      </button>
      <button
        type="button"
        use:pressable
        onclick={saveLogsToFile}
        disabled={exporting}
        aria-label={t.diagnosticsExportBtn}
        title={t.diagnosticsExportBtn}
        class="btn-primary press-spring h-8 w-8 rounded-[10px] disabled:opacity-45"
      >
        <Download size={13} />
      </button>
      {#if logs.length > 0}
        <span transition:badgePop|local class="inline-flex">
          <button
            type="button"
            use:pressable
            onclick={clearLogs}
            disabled={clearing}
            aria-label={t.diagnosticsClearBtn}
            title={t.diagnosticsClearBtn}
            class="btn-destructive-text press-spring h-8 w-8 rounded-[10px]"
          >
            <Trash2 size={13} />
          </button>
        </span>
      {/if}
    </div>
  </div>

  {#if savedFile}
    <div in:collapseReveal|local class="inset-field flex flex-col gap-2 p-3 text-[12px]">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-1.5 font-semibold" style="color: var(--text);">
          <CheckCircle2 size={14} />
          <span>{t.diagnosticsSavedTitle}</span>
          <span style="color: var(--text-muted);">({formatSize(savedFile.bytes)})</span>
        </div>
        <button
          type="button"
          onclick={copySavedPath}
          class="btn-secondary gpu-press h-7 rounded-[8px] px-2.5 text-[11px]"
        >
          {#if copiedPath}
            <Check size={12} />
          {:else}
            <Copy size={12} />
          {/if}
          <span>{t.diagnosticsCopyPathBtn}</span>
        </button>
      </div>
      <div
        class="rounded-[10px] border px-2.5 py-1.5 font-mono text-[11px] break-all select-all"
        style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
      >
        {savedFile.path}
      </div>
    </div>
  {/if}

  {#if exportError}
    <div
      in:collapseReveal|local
      class="inset-field flex items-start gap-2 p-3 text-[12px]"
      style="color: var(--red-text);"
    >
      <AlertCircle size={15} class="mt-0.5 shrink-0" />
      <span class="break-words">{exportError}</span>
    </div>
  {/if}

  {#if logs.length === 0}
    <div
      in:viewReveal|local={{ duration: 150, y: 4 }}
      class="inset-field flex items-center gap-2 px-4 py-5 text-[12px]"
      style="color: var(--text-muted);"
    >
      <AlertCircle size={15} />
      <span>{t.diagnosticsEmpty}</span>
    </div>
  {:else}
    {@const shownLogs = groupedLogs.slice(0, visibleCount)}
    <div class="flex flex-col gap-2">
      {#each shownLogs as group (group.entry.id)}
        {@const entry = group.entry}
        {@const open = !!expandedIds[entry.id]}
        <div
          class="overflow-hidden rounded-[12px] border text-[12px]"
          style="border-color: var(--border); background-color: var(--surface);"
        >
          <button
            type="button"
            use:pressable
            onclick={() => toggleExpanded(entry.id)}
            aria-expanded={open}
            class="press-spring press-row flex w-full items-start gap-2 px-3 py-2.5 text-left"
          >
            <span class="mt-0.5 shrink-0" style="color: var(--text-muted);">
              <ChevronRight size={13} class="transition-transform duration-150 {open ? 'rotate-90' : ''}" />
            </span>
            <div class="min-w-0 flex-1">
              <div class="flex flex-wrap items-center gap-1.5">
                <span
                  class="{isErrorLevel(entry.level) ? 'chip-red-text' : 'chip-neutral'} px-1.5 py-0.5 text-[10px] uppercase"
                >
                  {entry.level}
                </span>
                <span class="chip-neutral px-1.5 py-0.5 text-[10px]">
                  {entry.category}
                </span>
                {#if group.count > 1}
                  <span class="chip-neutral px-1.5 py-0.5 text-[10px] font-semibold">
                    ×{group.count}
                  </span>
                {/if}
                {#if entry.httpStatus !== null}
                  <span class="chip-red-text px-1.5 py-0.5 text-[10px]">
                    HTTP {entry.httpStatus}
                  </span>
                {/if}
                {#if entry.adapter}
                  <span class="truncate text-[10px] font-semibold" style="color: var(--text);">
                    {entry.adapter}
                  </span>
                {:else if entry.source}
                  <span class="truncate text-[10px]" style="color: var(--text-muted);">
                    {entry.source}
                  </span>
                {/if}
                <span class="ml-auto text-[10px]" style="color: var(--text-subtle);">
                  {formatTimestamp(group.latestAt)}
                </span>
              </div>
              <div class="mt-1 break-words font-medium" style="color: var(--text);">
                {entry.message}
              </div>
            </div>
          </button>

          <CollapsiblePanel {open}>
            <div
              class="flex flex-col gap-1 border-t px-3 py-2.5 font-mono text-[11px] break-all whitespace-pre-wrap"
              style="border-color: var(--border); color: var(--text-muted); background-color: var(--surface-subtle);"
            >
              {#if entry.failedUrl}
                <div>{t.diagFailedUrlLabel}: {entry.failedUrl}</div>
              {/if}
              {#if entry.resolvedUrl && entry.resolvedUrl !== entry.failedUrl}
                <div>{t.diagResolvedUrlLabel}: {entry.resolvedUrl}</div>
              {/if}
              {#if entry.chapterUrl}
                <div>{t.diagChapterUrlLabel}: {entry.chapterUrl}</div>
              {/if}
              {#if entry.parsingStage}
                <div>{t.diagStageLabel}: {entry.parsingStage}</div>
              {/if}
              {#if entry.apiError}
                <div>{t.diagApiErrorLabel}: {entry.apiError}</div>
              {/if}
              {#if entry.detail}
                <div class="mt-1">{entry.detail}</div>
              {/if}
              {#if entry.stackTrace}
                <div class="mt-1 opacity-85">{entry.stackTrace}</div>
              {/if}
              {#if !entry.failedUrl && !entry.chapterUrl && !entry.parsingStage && !entry.apiError && !entry.detail && !entry.stackTrace}
                <div>{t.diagNoAdditionalDetail}</div>
              {/if}
            </div>
          </CollapsiblePanel>
        </div>
      {/each}

      {#if groupedLogs.length > visibleCount}
        <button
          type="button"
          onclick={() => {
            visibleCount += 15;
          }}
          class="btn-secondary gpu-press h-9 w-full rounded-[12px] text-[12px]"
        >
          +{groupedLogs.length - visibleCount}
        </button>
      {/if}
    </div>
  {/if}
</div>
