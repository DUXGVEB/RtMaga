<script lang="ts">
  import { AlertCircle, ChevronRight, ExternalLink, RotateCw, ShieldCheck } from "lucide-svelte";
  import { collapseReveal, pressable, viewReveal } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import type { FailureCategoryGroup, FormattedAppError } from "../types";

  let {
    error,
    fallbackUrl = "",
    onReload,
    onOpenExternal,
    onVerify,
    verifying = false,
  }: {
    error: FormattedAppError;
    fallbackUrl?: string;
    onReload?: () => void;
    onOpenExternal?: (url: string) => void;
    onVerify?: (url: string) => void;
    verifying?: boolean;
  } = $props();

  let expanded = $state(false);
  const t = $derived(settingsStore.t);

  function groupLabel(group?: FailureCategoryGroup): string {
    switch (group) {
      case "source_detection":
        return t.errGroupSourceDetection;
      case "chapter_identification":
        return t.errGroupChapterId;
      case "content_loading":
        return t.errGroupContentLoading;
      case "image_extraction":
        return t.errGroupImageExtraction;
      case "access_permission":
        return t.errGroupAccessPermission;
      case "unsupported_format":
        return t.errGroupUnsupportedFormat;
      case "network":
        return t.errGroupNetwork;
      default:
        return t.errAppTitle;
    }
  }

  const codeLabel = $derived(error.reasonCode ?? error.code ?? "");
  const displayUrl = $derived(error.externalUrl || error.blockedUrl || fallbackUrl);
  const canVerify = $derived(
    Boolean(onVerify && (error.blockedUrl || error.code === "VERIFICATION_REQUIRED"))
  );
  const hasActions = $derived(Boolean(onReload || canVerify || (onOpenExternal && displayUrl)));
</script>

<div
  in:viewReveal|local={{ duration: 180, y: 8 }}
  class="glass-strong flex w-full max-w-[336px] flex-col rounded-[24px] p-5 text-left"
>
  <div class="flex flex-wrap items-center gap-2">
    <span class="chip-red-text px-2.5 py-1 text-[11.5px]">
      <AlertCircle size={13} strokeWidth={2.1} />
      <span>{groupLabel(error.failureGroup)}</span>
    </span>
    {#if codeLabel}
      <code
        class="rounded-full px-2.5 py-0.5 font-mono text-[10.5px] font-medium"
        style="background-color: var(--chip-bg); color: var(--text-muted);"
      >
        {codeLabel}
      </code>
    {/if}
  </div>

  <h2 class="mt-3 text-[17px] font-bold leading-snug" style="color: var(--text);">
    {error.title}
  </h2>

  <p class="mt-2 text-[12.5px] leading-relaxed break-words" style="color: var(--text-muted);">
    {error.detail}
  </p>

  {#if error.suggestedAction}
    <p class="mt-2.5 text-[12.5px] font-medium leading-relaxed" style="color: var(--text);">
      {error.suggestedAction}
    </p>
  {/if}

  {#if hasActions}
    <div class="mt-4 flex flex-wrap items-center gap-2">
      {#if onReload}
        <button
          type="button"
          use:pressable
          onclick={onReload}
          class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-4 text-[13px]"
        >
          <RotateCw size={14} strokeWidth={2.1} />
          <span>{t.retry}</span>
        </button>
      {/if}

      {#if canVerify && onVerify}
        <button
          type="button"
          use:pressable
          disabled={verifying}
          onclick={() => onVerify(error.blockedUrl || displayUrl)}
          class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3.5 text-[12.5px] disabled:opacity-45"
        >
          <ShieldCheck size={14} strokeWidth={2} />
          <span>{verifying ? t.waitingVerification : t.openVerification}</span>
        </button>
      {:else if onOpenExternal && displayUrl}
        <button
          type="button"
          use:pressable
          onclick={() => onOpenExternal(displayUrl)}
          class="btn-secondary press-spring h-10 rounded-[12px] px-3.5 text-[12.5px]"
        >
          <ExternalLink size={14} strokeWidth={2} />
          <span>{t.openInBrowserBtn}</span>
        </button>
      {/if}
    </div>
  {/if}

  <div class="my-3.5 h-px w-full" style="background-color: var(--divider);"></div>

  <button
    type="button"
    onclick={() => {
      expanded = !expanded;
    }}
    aria-expanded={expanded}
    class="flex w-full items-center gap-1.5 text-left text-[12.5px] font-medium"
    style="color: var(--text-muted);"
  >
    <ChevronRight
      size={14}
      strokeWidth={2}
      class="shrink-0 transition-transform duration-150 {expanded ? 'rotate-90' : ''}"
    />
    <span>Technical diagnostic details</span>
  </button>

  {#if expanded}
    <div
      transition:collapseReveal|local
      class="mt-2.5 flex flex-col gap-1 rounded-[14px] p-3 font-mono text-[11px] leading-relaxed break-all"
      style="background-color: var(--surface-inset); color: var(--text-muted);"
    >
      {#if codeLabel}
        <div>code: {codeLabel}</div>
      {/if}
      {#if error.reportId}
        <div>report_id: {error.reportId}</div>
      {/if}
      {#if error.failureGroup}
        <div>group: {error.failureGroup}</div>
      {/if}
      {#if displayUrl}
        <div>url: {displayUrl}</div>
      {/if}
    </div>
  {/if}
</div>
