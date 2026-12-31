<script lang="ts">
  import { getEngineTuneStrings } from "../engineTuneStrings";
  import { resolveNetworkBlockedCopy } from "../fetchFailureModel";
  import { getFetchFailureStrings } from "../fetchFailureStrings";
  import { pressable } from "../motion";
  import { fetchFailureStore } from "../stores/fetchFailure.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import GlassDialog from "./GlassDialog.svelte";

  const entry = $derived(fetchFailureStore.active);
  const busy = $derived(fetchFailureStore.busy);
  const lang = $derived(settingsStore.value.language);
  const str = $derived(getFetchFailureStrings(lang));
  const tuneStr = $derived(getEngineTuneStrings(lang));
  const canvasHtmlCount = $derived(
    entry?.failure.kind === "canvasProtected" ? (entry.failure.html_image_count ?? 0) : 0
  );

  const networkCopy = $derived.by(() => {
    if (!entry || entry.failure.kind !== "networkBlocked") return null;
    return resolveNetworkBlockedCopy(entry.failure, lang);
  });

  const dialogTitle = $derived.by(() => {
    if (!entry) return "";
    switch (entry.variant) {
      case "networkBlocked":
        return networkCopy?.title ?? str.networkBlockedTitle;
      case "loginWarning":
        return entry.failure.kind === "loginRequired" && entry.failure.expired
          ? str.loginExpiredTitle
          : str.loginWarningTitle;
      case "loginNotDetected":
        return str.loginNotDetectedTitle;
      case "loginRetryFailed":
        return str.loginRetryFailedTitle;
      case "loginGoogleBlocked":
        return str.loginGoogleBlockedTitle;
      case "loginTimedOut":
        return str.loginTimedOutTitle;
      case "paidContent":
        return str.paidContentTitle;
      case "challenge":
        return str.challengeTitle;
      case "challengeConfirm":
        return str.challengeConfirmTitle;
      case "challengeUnbypassable":
        return str.challengeUnbypassableTitle;
      case "challengeTimedOut":
        return str.challengeTimedOutTitle;
      case "canvasProtected":
        return str.canvasTitle;
      case "offline":
        return str.offlineTitle;
      case "timeout":
        return str.timeoutTitle;
      case "webviewUnavailable":
        return str.webviewUnavailableTitle;
      case "other":
        return str.otherErrorTitle;
    }
  });

  const dialogBody = $derived.by(() => {
    if (!entry) return "";
    switch (entry.variant) {
      case "networkBlocked":
        return networkCopy?.body ?? str.networkBlockedDnsGuide;
      case "loginWarning":
        return str.loginWarningBody;
      case "loginNotDetected":
        return str.loginNotDetectedBody;
      case "loginRetryFailed":
        return str.loginRetryFailedBody;
      case "loginGoogleBlocked":
        return str.loginGoogleBlockedBody;
      case "loginTimedOut":
        return str.loginTimedOutBody;
      case "paidContent":
        return str.paidContentBody;
      case "challenge":
        return str.challengePrompt;
      case "challengeConfirm":
        return str.challengeConfirmBody;
      case "challengeUnbypassable":
        return str.challengeUnbypassableBody(entry.url);
      case "challengeTimedOut":
        return str.challengeTimedOutBody;
      case "canvasProtected":
        return str.canvasPrompt;
      case "offline":
        return str.offlineBody;
      case "timeout":
        return str.timeoutBody;
      case "webviewUnavailable":
        return str.webviewUnavailableBody;
      case "other":
        return entry.failure.kind === "other" ? entry.failure.detail : entry.url;
    }
  });
</script><GlassDialog
  open={entry !== null}
  zIndex={90}
  onClose={() => {
    if (!busy) fetchFailureStore.cancelActive();
  }}
>
  {#if entry}
    <div class="flex flex-col gap-4">
      <div class="flex flex-col gap-1.5">
        <h3 class="text-[16px] font-bold leading-snug" style="color: var(--text);">
          {dialogTitle}
        </h3>
        {#if entry.host}
          <p class="truncate text-[12px] font-medium" style="color: var(--text-muted);">
            {entry.host}
          </p>
        {/if}
        <p class="mt-1 text-[13.5px] leading-relaxed" style="color: var(--text-soft);">
          {dialogBody}
        </p>
      </div>

      {#if entry.variant === "networkBlocked"}
        <div class="flex flex-col gap-2">
          <button
            type="button"
            use:pressable
            onclick={() => void fetchFailureStore.copyDnsHost()}
            class="btn-secondary press-spring h-10 w-full rounded-[12px] px-3 text-[13px] font-semibold"
          >
            {str.copyHostBtn}
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => void fetchFailureStore.openNetworkSettings()}
            class="btn-secondary press-spring h-10 w-full rounded-[12px] px-3 text-[13px] font-semibold"
          >
            {str.openNetworkSettingsBtn}
          </button>
          <div class="mt-0.5 flex gap-2">
            <button
              type="button"
              use:pressable
              onclick={() => fetchFailureStore.cancelActive()}
              class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold"
            >
              {str.cancelBtn}
            </button>
            <button
              type="button"
              use:pressable
              onclick={() => fetchFailureStore.retryActive()}
              class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold"
            >
              {str.retryBtn}
            </button>
          </div>
        </div>
      {:else if entry.variant === "loginWarning" || entry.variant === "loginNotDetected" || entry.variant === "loginGoogleBlocked" || entry.variant === "loginTimedOut"}
        <div class="flex gap-2">
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => fetchFailureStore.cancelActive()}
            class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {entry.variant === "loginGoogleBlocked" ? str.loginCloseBtn : str.cancelBtn}
          </button>
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => void fetchFailureStore.startHostLogin()}
            class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {entry.variant === "loginTimedOut" ? str.retryBtn : str.loginContinueBtn}
          </button>
        </div>
      {:else if entry.variant === "loginRetryFailed" || entry.variant === "paidContent"}
        <div class="flex gap-2">
          <button
            type="button"
            use:pressable
            onclick={() => fetchFailureStore.cancelActive()}
            class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold"
          >
            {str.loginCloseBtn}
          </button>
        </div>
      {:else if entry.variant === "challenge" || entry.variant === "challengeTimedOut"}
        <div class="flex gap-2">
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => fetchFailureStore.cancelActive()}
            class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {str.cancelBtn}
          </button>
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => void fetchFailureStore.startChallenge()}
            class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {entry.variant === "challengeTimedOut"
              ? str.retryBtn
              : str.challengeStartBtn}
          </button>
        </div>
      {:else if entry.variant === "challengeConfirm"}
        <div class="flex gap-2">
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => void fetchFailureStore.declineChallengeConfirm()}
            class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {str.challengeConfirmNoBtn}
          </button>
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => void fetchFailureStore.confirmChallengeVerified()}
            class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {str.challengeConfirmYesBtn}
          </button>
        </div>
      {:else if entry.variant === "challengeUnbypassable"}
        <div class="flex gap-2">
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => fetchFailureStore.cancelActive()}
            class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {str.cancelBtn}
          </button>
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => void fetchFailureStore.confirmChallengeBrowserFallback()}
            class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {str.confirmBtn}
          </button>
        </div>
      {:else if entry.variant === "canvasProtected"}
        <div class="flex flex-col gap-2">
          {#if canvasHtmlCount <= 0}
            <p class="text-[12px]" style="color: var(--text-muted);">
              {tuneStr.canvasNoHtmlHint}
            </p>
          {/if}
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => void fetchFailureStore.confirmCanvasWebView()}
            class="btn-primary press-spring h-10 w-full rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {tuneStr.openInWebViewBtn}
          </button>
          <button
            type="button"
            use:pressable
            disabled={busy || canvasHtmlCount <= 0}
            onclick={() => void fetchFailureStore.confirmCanvasAppReader()}
            class="btn-secondary press-spring h-10 w-full rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-40"
          >
            {tuneStr.readInAppReaderBtn}
          </button>
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => fetchFailureStore.cancelActive()}
            class="press-spring h-9 w-full rounded-[12px] px-3 text-[12.5px] font-medium"
            style="color: var(--text-muted);"
          >
            {str.cancelBtn}
          </button>
        </div>
      {:else}
        <div class="flex gap-2">
          <button
            type="button"
            use:pressable
            onclick={() => fetchFailureStore.cancelActive()}
            class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold"
          >
            {str.cancelBtn}
          </button>
          {#if entry.onRetry}
            <button
              type="button"
              use:pressable
              onclick={() => fetchFailureStore.retryActive()}
              class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold"
            >
              {str.retryBtn}
            </button>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</GlassDialog>
