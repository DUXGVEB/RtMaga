<script lang="ts">
  import { resolveNetworkBlockedCopy } from "../fetchFailureModel";
  import { FETCH_FAILURE_STRINGS } from "../fetchFailureStrings";
  import { pressable } from "../motion";
  import { fetchFailureStore } from "../stores/fetchFailure.svelte";
  import GlassDialog from "./GlassDialog.svelte";

  const entry = $derived(fetchFailureStore.active);
  const busy = $derived(fetchFailureStore.busy);

  const networkCopy = $derived.by(() => {
    if (!entry || entry.failure.kind !== "networkBlocked") return null;
    return resolveNetworkBlockedCopy(entry.failure);
  });

  const dialogTitle = $derived.by(() => {
    if (!entry) return "";
    switch (entry.variant) {
      case "networkBlocked":
        return networkCopy?.title ?? FETCH_FAILURE_STRINGS.networkBlockedTitle;
      case "challenge":
        return FETCH_FAILURE_STRINGS.challengeTitle;
      case "challengeTimedOut":
        return FETCH_FAILURE_STRINGS.challengeTimedOutTitle;
      case "canvasProtected":
        return FETCH_FAILURE_STRINGS.canvasTitle;
      case "offline":
        return FETCH_FAILURE_STRINGS.offlineTitle;
      case "timeout":
        return FETCH_FAILURE_STRINGS.timeoutTitle;
      case "webviewUnavailable":
        return FETCH_FAILURE_STRINGS.webviewUnavailableTitle;
      case "other":
        return FETCH_FAILURE_STRINGS.otherErrorTitle;
    }
  });

  const dialogBody = $derived.by(() => {
    if (!entry) return "";
    switch (entry.variant) {
      case "networkBlocked":
        return networkCopy?.body ?? FETCH_FAILURE_STRINGS.networkBlockedDnsGuide;
      case "challenge":
        return FETCH_FAILURE_STRINGS.challengePrompt;
      case "challengeTimedOut":
        return FETCH_FAILURE_STRINGS.challengeTimedOutBody;
      case "canvasProtected":
        return FETCH_FAILURE_STRINGS.canvasPrompt;
      case "offline":
        return FETCH_FAILURE_STRINGS.offlineBody;
      case "timeout":
        return FETCH_FAILURE_STRINGS.timeoutBody;
      case "webviewUnavailable":
        return FETCH_FAILURE_STRINGS.webviewUnavailableBody;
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
            {FETCH_FAILURE_STRINGS.copyHostBtn}
          </button>
          <button
            type="button"
            use:pressable
            onclick={() => void fetchFailureStore.openNetworkSettings()}
            class="btn-secondary press-spring h-10 w-full rounded-[12px] px-3 text-[13px] font-semibold"
          >
            {FETCH_FAILURE_STRINGS.openNetworkSettingsBtn}
          </button>
          <div class="mt-0.5 flex gap-2">
            <button
              type="button"
              use:pressable
              onclick={() => fetchFailureStore.cancelActive()}
              class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold"
            >
              {FETCH_FAILURE_STRINGS.cancelBtn}
            </button>
            <button
              type="button"
              use:pressable
              onclick={() => fetchFailureStore.retryActive()}
              class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold"
            >
              {FETCH_FAILURE_STRINGS.retryBtn}
            </button>
          </div>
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
            {FETCH_FAILURE_STRINGS.cancelBtn}
          </button>
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => void fetchFailureStore.startChallenge()}
            class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {entry.variant === "challengeTimedOut"
              ? FETCH_FAILURE_STRINGS.retryBtn
              : FETCH_FAILURE_STRINGS.challengeStartBtn}
          </button>
        </div>
      {:else if entry.variant === "canvasProtected"}
        <div class="flex gap-2">
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => fetchFailureStore.cancelActive()}
            class="btn-secondary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {FETCH_FAILURE_STRINGS.cancelBtn}
          </button>
          <button
            type="button"
            use:pressable
            disabled={busy}
            onclick={() => void fetchFailureStore.confirmCanvasWebView()}
            class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold disabled:opacity-50"
          >
            {FETCH_FAILURE_STRINGS.confirmBtn}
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
            {FETCH_FAILURE_STRINGS.cancelBtn}
          </button>
          {#if entry.onRetry}
            <button
              type="button"
              use:pressable
              onclick={() => fetchFailureStore.retryActive()}
              class="btn-primary press-spring h-10 flex-1 rounded-[12px] px-3 text-[13px] font-semibold"
            >
              {FETCH_FAILURE_STRINGS.retryBtn}
            </button>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</GlassDialog>
