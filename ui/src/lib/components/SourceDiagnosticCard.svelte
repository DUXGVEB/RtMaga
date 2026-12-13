<script lang="ts">
  import {
    AlertCircle,
    Bug,
    ExternalLink,
    Loader2,
    RefreshCw,
    Settings,
    ShieldCheck,
  } from "lucide-svelte";
  import { pressable, viewReveal } from "../motion";
  import { feedbackDraft } from "../stores/feedbackDraft.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import type { FailureCategoryGroup, FormattedAppError } from "../types";

  let {
    error,
    fallbackUrl,
    verifying = false,
    compact = false,
    onRetry,
    onVerify,
    onOpenExternal,
    onOpenNetworkSettings,
  }: {
    error: FormattedAppError;
    fallbackUrl?: string;
    verifying?: boolean;
    compact?: boolean;
    onRetry?: () => void;
    onVerify?: (url: string) => void;
    onOpenExternal?: (url: string) => void;
    onOpenNetworkSettings?: () => void;
  } = $props();

  const t = $derived(settingsStore.t);
  const report = $derived(error.report);
  const targetUrl = $derived(
    error.externalUrl || error.blockedUrl || fallbackUrl || ""
  );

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

  function showVerifyAction(): boolean {
    if (!onVerify || !targetUrl) return false;
    return (
      Boolean(error.blockedUrl) ||
      report?.recoveryActions.includes("complete_verification") === true ||
      error.code === "VERIFICATION_REQUIRED"
    );
  }

  function showBrowserReadingAction(): boolean {
    if (!onOpenExternal || !targetUrl) return false;
    return (
      Boolean(error.externalUrl) ||
      error.browserReadingAvailable === true ||
      report?.recoveryActions.includes("open_browser_reading_mode") === true ||
      report?.recoveryActions.includes("open_original_website") === true
    );
  }

  function showNetworkAction(): boolean {
    if (!onOpenNetworkSettings) return false;
    return (
      report?.recoveryActions.includes("configure_network_or_proxy") === true ||
      error.code === "GEO_RESTRICTION" ||
      error.code === "NETWORK_TIMEOUT" ||
      error.code === "TLS_CONNECTION_FAILED" ||
      error.code === "DNS_RESOLUTION_FAILED"
    );
  }

  function browserBtnLabel(): string {
    if (report?.recoveryActions.includes("open_browser_reading_mode")) {
      return t.errActionOpenBrowserReading;
    }
    if (report?.recoveryActions.includes("open_original_website")) {
      return t.errActionOpenOriginalSite;
    }
    return t.openInBrowserBtn;
  }
</script>

<div
  in:viewReveal|local={{ duration: 170, y: 6 }}
  class="glass-strong flex flex-col gap-3 rounded-[22px] text-left {compact ? 'p-4 text-xs' : 'p-5 text-sm'}"
>
  <div class="flex flex-wrap items-center gap-2">
    <span class="chip-red-text px-2.5 py-1 text-[11px]">
      <AlertCircle size={12} />
      <span>{groupLabel(error.failureGroup)}</span>
    </span>
    {#if error.reasonCode || error.code}
      <code
        class="rounded-full px-2 py-0.5 font-mono text-[10.5px] font-medium"
        style="background-color: var(--chip-bg); color: var(--text-muted);"
      >
        {error.reasonCode ?? error.code}
      </code>
    {/if}
    {#if error.reportId}
      <code
        class="rounded-full px-2 py-0.5 font-mono text-[10.5px]"
        style="background-color: var(--chip-bg); color: var(--text-muted);"
      >
        #{error.reportId}
      </code>
    {/if}
  </div>

  <div class="flex flex-col gap-1.5">
    <div class="text-[16px] font-bold" style="color: var(--text);">{error.title}</div>
    <p class="text-[12.5px] leading-relaxed break-words" style="color: var(--text-muted);">
      {error.detail}
    </p>
    {#if error.suggestedAction}
      <p class="text-[12.5px] font-medium leading-relaxed" style="color: var(--text);">
        {error.suggestedAction}
      </p>
    {/if}
  </div>

  <div class="flex flex-wrap items-center gap-2 pt-1">
    {#if showVerifyAction()}
      <button
        type="button"
        use:pressable
        disabled={verifying}
        onclick={() => onVerify?.(error.blockedUrl || targetUrl)}
        class="btn-primary press-spring h-9 rounded-[12px] px-3.5 text-[12px] disabled:opacity-50"
      >
        {#if verifying}
          <Loader2 size={13} class="animate-spin" />
          <span>{t.waitingVerification}</span>
        {:else}
          <ShieldCheck size={13} />
          <span>{t.openVerification}</span>
        {/if}
      </button>
    {/if}

    {#if showBrowserReadingAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onOpenExternal?.(error.externalUrl || targetUrl)}
        class="btn-secondary press-spring h-9 rounded-[12px] px-3.5 text-[12px]"
      >
        <ExternalLink size={13} />
        <span>{browserBtnLabel()}</span>
      </button>
    {/if}

    {#if onRetry && error.retryable !== false}
      <button
        type="button"
        use:pressable
        onclick={onRetry}
        class="btn-primary press-spring h-9 rounded-[12px] px-3.5 text-[12px]"
      >
        <RefreshCw size={13} />
        <span>{t.retry}</span>
      </button>
    {/if}

    {#if showNetworkAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onOpenNetworkSettings?.()}
        class="btn-secondary press-spring h-9 rounded-[12px] px-3.5 text-[12px]"
      >
        <Settings size={13} />
        <span>{t.errActionNetworkSettings}</span>
      </button>
    {/if}

    <button
      type="button"
      use:pressable
      onclick={() => {
        const codeLabel = error.reasonCode ?? error.code ?? t.errGenericTitle;
        const idLine = error.reportId ? `\nReport ID: ${error.reportId}` : "";
        feedbackDraft.setPrefill({
          kind: "bug",
          title: `[${t.diagSourceReportPrefix}] ${codeLabel}: ${error.title}`,
          description: `${t.errTechCode}: ${codeLabel}${idLine}\n${t.feedbackDescLabel}: ${error.detail}`,
          attachLogs: false,
        });
        router.goSettings("sources", "feedback");
      }}
      class="btn-secondary press-spring h-9 rounded-[12px] px-3.5 text-[12px]"
    >
      <Bug size={13} />
      <span>{t.feedbackReportSourceShortcut}</span>
    </button>
  </div>
</div>
