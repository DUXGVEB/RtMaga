<script lang="ts">
  import {
    Bug,
    CheckSquare,
    Copy,
    Download,
    ExternalLink,
    Lightbulb,
    Loader2,
    RefreshCw,
    Square,
  } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError } from "../api";
  import { pressable } from "../motion";
  import { feedbackDraft } from "../stores/feedbackDraft.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { DiagnosticLogEntry, FeedbackReportKind } from "../types";
  import CollapsiblePanel from "./CollapsiblePanel.svelte";
  import ToggleSwitch from "./ToggleSwitch.svelte";

  let kind = $state<FeedbackReportKind>("bug");
  let title = $state("");
  let titleError = $state<string | null>(null);
  let titleInputEl = $state<HTMLInputElement | null>(null);
  let description = $state("");
  let attachLogs = $state(false);

  let logs = $state<DiagnosticLogEntry[]>([]);
  let loadingLogs = $state(false);
  let logsLoaded = $state(false);
  let selectedLogIds = $state<Set<number>>(new Set());
  let busyAction = $state<"github" | "copy" | "save" | null>(null);

  const t = $derived(settingsStore.t);

  async function refreshLogs(selectNewest = false) {
    loadingLogs = true;
    try {
      const loaded = await api.listDiagnosticLogs(100);
      logs = loaded;
      if (selectNewest && loaded.length > 0 && selectedLogIds.size === 0) {
        selectedLogIds = new Set(loaded.slice(0, 3).map((l) => l.id));
      } else {
        const valid = new Set(loaded.map((l) => l.id));
        selectedLogIds = new Set([...selectedLogIds].filter((id) => valid.has(id)));
      }
    } catch {
      logs = [];
    } finally {
      logsLoaded = true;
      loadingLogs = false;
    }
  }

  onMount(() => {
    const draft = feedbackDraft.consume();
    if (draft) {
      kind = draft.kind;
      title = draft.title;
      description = draft.description;
      attachLogs = draft.attachLogs;
      if (draft.attachLogs) {
        void refreshLogs(true);
      }
    }
  });

  $effect(() => {
    if (attachLogs && !logsLoaded && !loadingLogs) {
      void refreshLogs(false);
    }
  });

  function toggleLogId(id: number) {
    const next = new Set(selectedLogIds);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    selectedLogIds = next;
  }

  function selectAllLogs() {
    selectedLogIds = new Set(logs.map((l) => l.id));
  }

  function clearSelectedLogs() {
    selectedLogIds = new Set();
  }

  function buildPayload() {
    return {
      kind,
      title: title.trim(),
      description: description.trim(),
      attachLogs,
      logIds: attachLogs ? [...selectedLogIds] : [],
    };
  }

  function validateTitle(): boolean {
    if (!title.trim()) {
      titleError = t.feedbackTitleRequired;
      titleInputEl?.focus();
      titleInputEl?.scrollIntoView({ behavior: "smooth", block: "center" });
      return false;
    }
    titleError = null;
    return true;
  }

  async function submitGithub() {
    if (!validateTitle()) return;
    busyAction = "github";
    try {
      const report = await api.buildFeedbackReport(buildPayload());
      if (report.urlTruncated) {
        await navigator.clipboard.writeText(report.markdown).catch(() => {});
      }
      await api.openExternalUrl(report.githubIssueUrl);
      toasts.push(t.feedbackOpenedGithubToast(report.urlTruncated), "success", 3800);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
    } finally {
      busyAction = null;
    }
  }

  async function copyMarkdown() {
    if (!validateTitle()) return;
    busyAction = "copy";
    try {
      const report = await api.buildFeedbackReport(buildPayload());
      await navigator.clipboard.writeText(report.markdown);
      toasts.push(t.feedbackCopiedToast, "success", 2600);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
    } finally {
      busyAction = null;
    }
  }

  async function saveMarkdownFile() {
    if (!validateTitle()) return;
    busyAction = "save";
    try {
      const saved = await api.saveFeedbackReportFile(buildPayload());
      toasts.push(t.feedbackSavedFileToast(saved.path), "success", 3800);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
    } finally {
      busyAction = null;
    }
  }

  function formatTs(unix: number): string {
    try {
      return new Date(unix * 1000).toLocaleString(settingsStore.locale);
    } catch {
      return String(unix);
    }
  }
</script>

<div class="flex flex-col gap-3.5 text-[12.5px]">
  <div class="flex flex-col gap-1.5">
    <span class="font-semibold" style="color: var(--text);">{t.feedbackKindLabel}</span>
    <div class="grid grid-cols-2 gap-2">
      <button
        type="button"
        onclick={() => (kind = "bug")}
        class="{kind === 'bug' ? 'btn-primary' : 'btn-secondary'} gpu-press h-10 rounded-[12px] text-[12.5px]"
      >
        <Bug size={14} />
        <span>{t.feedbackKindBug}</span>
      </button>

      <button
        type="button"
        onclick={() => (kind = "suggestion")}
        class="{kind === 'suggestion' ? 'btn-primary' : 'btn-secondary'} gpu-press h-10 rounded-[12px] text-[12.5px]"
      >
        <Lightbulb size={14} />
        <span>{t.feedbackKindSuggestion}</span>
      </button>
    </div>
  </div>

  <label class="flex flex-col gap-1.5">
    <span class="font-semibold" style="color: var(--text);">{t.feedbackTitleLabel}</span>
    <input
      bind:this={titleInputEl}
      type="text"
      bind:value={title}
      oninput={() => {
        if (titleError && title.trim()) titleError = null;
      }}
      placeholder={t.feedbackTitlePlaceholder}
      aria-invalid={Boolean(titleError)}
      aria-describedby={titleError ? "feedback-title-error" : undefined}
      class="inset-field h-10 px-3 text-[13px] outline-none"
      style={titleError ? "border-color: var(--red-text);" : ""}
    />
    {#if titleError}
      <span
        id="feedback-title-error"
        role="alert"
        class="text-[11.5px] font-semibold"
        style="color: var(--red-text);"
      >
        {titleError}
      </span>
    {/if}
  </label>

  <label class="flex flex-col gap-1.5">
    <span class="font-semibold" style="color: var(--text);">{t.feedbackDescLabel}</span>
    <textarea
      rows="5"
      bind:value={description}
      placeholder={t.feedbackDescPlaceholder}
      class="inset-field w-full p-3 text-[13px] outline-none"
    ></textarea>
  </label>

  <div class="inset-field flex flex-col gap-2.5 p-3">
    <div class="flex items-center justify-between gap-2">
      <div class="min-w-0 font-semibold" style="color: var(--text);">{t.feedbackAttachLogsLabel}</div>
      <ToggleSwitch
        size="sm"
        checked={attachLogs}
        ariaLabel={t.feedbackAttachLogsLabel}
        onchange={(checked) => {
          attachLogs = checked;
        }}
      />
    </div>

    <CollapsiblePanel open={attachLogs}>
      <div class="flex flex-col gap-2.5">
        <div class="flex flex-wrap items-center justify-between gap-2 border-t pt-2" style="border-color: var(--divider);">
          <span class="text-[11px] font-medium" style="color: var(--text-muted);">
            {t.feedbackSelectedCount(selectedLogIds.size)}
          </span>
          <div class="flex items-center gap-1.5">
            <button
              type="button"
              onclick={() => void refreshLogs(false)}
              disabled={loadingLogs}
              aria-label={t.retry}
              class="btn-secondary gpu-press h-8 w-8 rounded-[10px]"
            >
              <RefreshCw size={12} class={loadingLogs ? "animate-spin" : ""} />
            </button>
            <button
              type="button"
              onclick={selectAllLogs}
              disabled={loadingLogs || logs.length === 0}
              class="btn-secondary gpu-press h-8 rounded-[10px] px-2.5 text-[11px] disabled:opacity-45"
            >
              <CheckSquare size={11} />
              <span>{t.feedbackSelectAllLogs}</span>
            </button>
            <button
              type="button"
              onclick={clearSelectedLogs}
              disabled={loadingLogs || selectedLogIds.size === 0}
              class="btn-secondary gpu-press h-8 rounded-[10px] px-2.5 text-[11px] disabled:opacity-45"
            >
              <Square size={11} />
              <span>{t.feedbackClearSelectedLogs}</span>
            </button>
          </div>
        </div>

        {#if loadingLogs}
          <div class="py-4 text-center text-[11px]" style="color: var(--text-muted);">
            {t.calculating}
          </div>
        {:else if logs.length === 0}
          <div class="py-3 text-center text-[11px]" style="color: var(--text-muted);">
            {t.feedbackNoLogsAvailable}
          </div>
        {:else}
          <div class="flex max-h-60 flex-col gap-1.5 overflow-y-auto overscroll-contain touch-pan-y pr-1">
            {#each logs as log (log.id)}
              {@const checked = selectedLogIds.has(log.id)}
              <label
                class="flex cursor-pointer items-start gap-2.5 rounded-[12px] border px-2.5 py-2"
                style="border-color: {checked ? 'var(--text)' : 'var(--border)'}; background-color: var(--surface);"
              >
                <input
                  type="checkbox"
                  {checked}
                  onchange={() => toggleLogId(log.id)}
                  class="mt-0.5 shrink-0"
                />
                <div class="min-w-0 flex-1">
                  <div class="flex flex-wrap items-center gap-1.5 text-[10px]">
                    <span
                      class="{log.level === 'crash' || log.level === 'error'
                        ? 'chip-red-text'
                        : 'chip-neutral'} px-1.5 py-0.5 uppercase"
                    >
                      {log.level}
                    </span>
                    <span class="font-mono font-semibold" style="color: var(--text);">{log.category}</span>
                    {#if log.source}
                      <span class="truncate" style="color: var(--text-muted);">· {log.source}</span>
                    {/if}
                    <span class="ml-auto" style="color: var(--text-subtle);">{formatTs(log.createdAt)}</span>
                  </div>
                  <div class="mt-0.5 line-clamp-2 text-[11px]" style="color: var(--text);">
                    {log.message}
                  </div>
                </div>
              </label>
            {/each}
          </div>
        {/if}
      </div>
    </CollapsiblePanel>
  </div>

  <div class="flex flex-wrap items-center gap-2 pt-1">
    <button
      type="button"
      disabled={busyAction !== null}
      onclick={() => void submitGithub()}
      class="btn-primary gpu-press h-10 rounded-[12px] px-4 text-[12.5px] disabled:opacity-45"
    >
      {#if busyAction === "github"}
        <Loader2 size={13} class="animate-spin" />
      {:else}
        <ExternalLink size={13} />
      {/if}
      <span>{t.feedbackOpenGithubBtn}</span>
    </button>

    <button
      type="button"
      disabled={busyAction !== null}
      onclick={() => void copyMarkdown()}
      class="btn-secondary gpu-press h-10 rounded-[12px] px-3.5 text-[12.5px] disabled:opacity-45"
    >
      <Copy size={13} />
      <span>{t.feedbackCopyMarkdownBtn}</span>
    </button>

    <button
      type="button"
      disabled={busyAction !== null}
      onclick={() => void saveMarkdownFile()}
      class="btn-secondary gpu-press h-10 rounded-[12px] px-3.5 text-[12.5px] disabled:opacity-45"
    >
      <Download size={13} />
      <span>{t.feedbackSaveFileBtn}</span>
    </button>
  </div>
</div>
