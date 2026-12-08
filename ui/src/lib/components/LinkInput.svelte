<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    ArrowRight,
    ClipboardPaste,
    Link2,
    X,
  } from "lucide-svelte";
  import { api, formatAppError } from "../api";
  import { collapseReveal, pressable } from "../motion";
  import { libraryCache } from "../stores/libraryCache.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { FormattedAppError } from "../types";
  import { classifyUrlInput, extractSharedUrl } from "../urlInput";
  import LatticeLoader from "./LatticeLoader.svelte";
  import SourceDiagnosticCard from "./SourceDiagnosticCard.svelte";

  let nextResolveRequestId = 1;
  let urlInput = $state("");
  let inputEl = $state<HTMLInputElement | null>(null);
  let loading = $state(false);
  let verifying = $state(false);
  let loggingIn = $state(false);
  let pasting = $state(false);
  let lastSubmittedUrl = $state("");
  let errorState = $state<FormattedAppError | null>(null);
  let isDestroyed = false;
  let submitSeq = 0;
  let activeRequestId: number | null = null;

  const t = $derived(settingsStore.t);

  function isCancelledError(err: unknown): boolean {
    if (typeof err === "object" && err !== null && "kind" in err) {
      const k = (err as { kind?: unknown }).kind;
      return typeof k === "string" && k.trim().toLowerCase() === "cancelled";
    }
    return false;
  }

  function cancelSubmit() {
    submitSeq += 1;
    const reqId = activeRequestId;
    activeRequestId = null;
    loading = false;
    if (reqId !== null) {
      void api.cancelResolveUrl(reqId).catch(() => {});
    }
  }

  onDestroy(() => {
    isDestroyed = true;
    if (loading || activeRequestId !== null) {
      cancelSubmit();
    }
  });

  async function submit(raw?: string) {
    const target = (raw ?? urlInput).trim();
    if (!target || loading) return;

    const classified = classifyUrlInput(target);
    if (classified.kind === "keyword") {
      urlInput = "";
      errorState = null;
      router.goSources(classified.query);
      return;
    }

    const resolveTarget = classified.kind === "direct_link" ? classified.url : classified.raw;
    const seq = ++submitSeq;
    const reqId = nextResolveRequestId++;
    activeRequestId = reqId;
    loading = true;
    lastSubmittedUrl = resolveTarget;
    errorState = null;

    try {
      const res = await api.resolveUrl(resolveTarget, reqId);
      if (isDestroyed || seq !== submitSeq) return;
      if (res.kind === "catalog" && res.catalog) {
        urlInput = "";
        libraryCache.invalidateSources();
        router.goBrowse(res.catalog.url, res.catalog, false, res.catalog.sourceId ?? undefined);
      } else if (res.manga) {
        urlInput = "";
        libraryCache.setMangaDetail(res.manga);
        libraryCache.invalidateSources();
        if (res.startAt) {
          router.goReader(res.manga.id, res.startAt.url);
        } else {
          router.goManga(res.manga.id);
        }
      } else {
        errorState = formatAppError(
          new Error(t.errMangaDetailsLoadFailed),
          settingsStore.value.language
        );
      }
    } catch (err) {
      if (isDestroyed || seq !== submitSeq) return;
      if (!isCancelledError(err)) {
        errorState = formatAppError(err, settingsStore.value.language);
      }
    } finally {
      if (!isDestroyed && seq === submitSeq) {
        loading = false;
        activeRequestId = null;
      }
    }
  }

  function clearUrlInput() {
    if (loading) return;
    urlInput = "";
    errorState = null;
    inputEl?.focus();
  }

  async function pasteFromClipboard() {
    if (loading || pasting) return;
    pasting = true;
    errorState = null;
    try {
      // Prefer native OS clipboard bridge (works reliably on Android WebView & Windows WebView2
      // where `navigator.clipboard.readText()` is blocked on `http://tauri.localhost`).
      let nativeReadSucceeded = false;
      try {
        const nativeText = await api.readClipboardText();
        nativeReadSucceeded = true;
        if (nativeText && nativeText.trim().length > 0) {
          urlInput = extractSharedUrl(nativeText) ?? nativeText.trim();
          inputEl?.focus();
          return;
        }
      } catch {
        // Fall back to Web Clipboard API below (e.g. browser dev preview).
      }

      if (
        typeof navigator !== "undefined" &&
        navigator.clipboard &&
        typeof navigator.clipboard.readText === "function"
      ) {
        try {
          const rawText = (await navigator.clipboard.readText()).trim();
          if (rawText) {
            urlInput = extractSharedUrl(rawText) ?? rawText;
            inputEl?.focus();
            return;
          }
          toasts.push(t.clipboardEmptyError, "info", 2400);
          inputEl?.focus();
          return;
        } catch (err) {
          if (nativeReadSucceeded) {
            toasts.push(t.clipboardEmptyError, "info", 2400);
            inputEl?.focus();
            return;
          }
          const name = err instanceof Error ? err.name : "";
          if (name === "NotAllowedError" || name === "SecurityError") {
            toasts.push(t.clipboardPermissionError, "info", 3200);
          } else {
            toasts.push(t.clipboardUnsupportedError, "info", 2800);
          }
          inputEl?.focus();
          return;
        }
      }

      toasts.push(
        nativeReadSucceeded ? t.clipboardEmptyError : t.clipboardUnsupportedError,
        "info",
        2400
      );
      inputEl?.focus();
    } finally {
      pasting = false;
    }
  }

  async function handleOpenExternal(targetUrl?: string) {
    const target = targetUrl || errorState?.externalUrl || lastSubmittedUrl;
    if (!target) return;
    try {
      await api.openExternalUrl(target);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error");
    }
  }

  function handlePaste(e: ClipboardEvent) {
    const pasted = e.clipboardData?.getData("text")?.trim();
    if (!pasted) return;
    const extracted = extractSharedUrl(pasted);
    if (extracted) {
      e.preventDefault();
      urlInput = extracted;
      errorState = null;
    }
  }

  async function handleManualVerify(targetUrl?: string) {
    const target = targetUrl || errorState?.blockedUrl || lastSubmittedUrl;
    if (!target || verifying) return;
    verifying = true;
    try {
      toasts.push(t.toastOpeningVerify, "info", 4500);
      await api.openManualVerification(target);
      if (isDestroyed) return;
      toasts.push(t.toastVerifyDone, "success");
      await submit(target);
    } catch (err) {
      if (isDestroyed) return;
      if (!isCancelledError(err)) {
        errorState = formatAppError(err, settingsStore.value.language);
      }
    } finally {
      if (!isDestroyed) {
        verifying = false;
      }
    }
  }

  async function handleBrowserLogin(targetUrl: string) {
    const target = targetUrl || lastSubmittedUrl || urlInput.trim();
    if (!target || loggingIn) return;
    loggingIn = true;
    try {
      toasts.push(t.errActionOpeningLogin, "info", 4500);
      const outcome = await api.openBrowserLoginSession(target);
      if (isDestroyed) return;
      if (outcome.cookiesSynced) {
        toasts.push(t.toastLoginSynced, "success");
        await submit(target);
      } else {
        toasts.push(t.toastLoginExternalOpened, "info", 4500);
      }
    } catch (err) {
      if (isDestroyed) return;
      if (!isCancelledError(err)) {
        errorState = formatAppError(err, settingsStore.value.language);
      }
    } finally {
      if (!isDestroyed) {
        loggingIn = false;
      }
    }
  }
</script>

<div class="w-full max-w-2xl">
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void submit();
    }}
    class="surface-card flex flex-col gap-2 rounded-2xl p-2 transition-shadow duration-150 focus-within:ring-2 sm:flex-row sm:items-center sm:gap-2"
    style="--tw-ring-color: var(--accent-soft);"
  >
    <div class="flex min-w-0 flex-1 items-center gap-2.5 px-2 sm:pl-2.5 sm:pr-0">
      <div class="shrink-0" style="color: var(--text-muted);">
        <Link2 size={18} />
      </div>

      <input
        bind:this={inputEl}
        type="text"
        inputmode="url"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        bind:value={urlInput}
        oninput={() => {
          if (errorState) errorState = null;
        }}
        onpaste={handlePaste}
        disabled={loading}
        placeholder={t.linkPlaceholder}
        class="min-w-0 flex-1 bg-transparent py-2 text-sm outline-none placeholder:opacity-65"
        style="color: var(--text);"
      />
    </div>

    <div class="flex shrink-0 items-center justify-end gap-1.5">
      <!-- Paste URL Button -->
      <button
        type="button"
        onclick={pasteFromClipboard}
        disabled={loading || pasting}
        class="btn-3d btn-3d-surface gpu-press inline-flex min-h-[42px] flex-1 items-center justify-center gap-1.5 rounded-xl border px-3 py-1.5 text-xs font-medium hover:opacity-85 disabled:opacity-40 sm:min-h-[38px] sm:flex-initial"
        style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text);"
        title={t.pasteUrlBtn}
        aria-label={t.pasteUrlBtn}
      >
        <ClipboardPaste size={14} />
        <span>{t.pasteUrlBtn}</span>
      </button>

      <!-- Clear / Cancel URL Button: positioned immediately left of Open Manga -->
      <button
        type="button"
        onclick={() => (loading ? cancelSubmit() : clearUrlInput())}
        disabled={!loading && !urlInput && !errorState}
        class="btn-3d btn-3d-surface gpu-press inline-flex min-h-[42px] min-w-[42px] shrink-0 items-center justify-center gap-1 rounded-xl border px-2.5 py-1.5 text-xs font-medium hover:opacity-85 disabled:opacity-35 sm:min-h-[38px] sm:min-w-0"
        style="background-color: var(--surface-subtle); border-color: var(--border); color: {loading ? 'var(--danger)' : 'var(--text-muted)'};"
        title={loading ? t.cancel : t.clearUrlBtn}
        aria-label={loading ? t.cancel : t.clearUrlBtn}
      >
        <X size={14} />
        <span class="hidden sm:inline">{loading ? t.cancel : t.clearUrlBtn}</span>
      </button>

      <!-- Primary Open Manga Button -->
      <button
        type="submit"
        use:pressable
        disabled={loading || !urlInput.trim()}
        class="btn-3d btn-3d-accent gpu-press flex min-h-[42px] flex-1 shrink-0 items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-sm font-semibold hover:opacity-92 disabled:opacity-45 sm:min-h-[38px] sm:flex-initial"
        style="background-color: var(--accent); color: var(--accent-fg);"
      >
        {#if loading}
          <LatticeLoader size="xs" tone="inherit" label={t.fetching} showTimer inline />
        {:else}
          <span>{t.open}</span>
          <ArrowRight size={15} />
        {/if}
      </button>
    </div>
  </form>

  {#if errorState}
    <div transition:collapseReveal|local class="mt-3">
      <SourceDiagnosticCard
        error={errorState}
        fallbackUrl={lastSubmittedUrl || urlInput.trim() || undefined}
        {verifying}
        {loggingIn}
        onRetry={() => void submit(lastSubmittedUrl || urlInput.trim())}
        onVerify={(u) => void handleManualVerify(u)}
        onLogin={(u) => void handleBrowserLogin(u)}
        onOpenExternal={(u) => void handleOpenExternal(u)}
        onOpenNetworkSettings={() => router.goSettings("network")}
      />
    </div>
  {/if}
</div>
