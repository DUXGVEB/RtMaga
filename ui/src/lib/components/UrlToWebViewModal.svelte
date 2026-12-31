<script lang="ts">
  import { ClipboardPaste, Globe, Loader2, X } from "lucide-svelte";
  import { tick } from "svelte";
  import { api } from "../api";
  import { pressable } from "../motion";
  import { fetchFailureStore } from "../stores/fetchFailure.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { classifyUrlInput } from "../urlInput";
  import GlassDialog from "./GlassDialog.svelte";

  const t = $derived(settingsStore.t);
  const open = $derived(fetchFailureStore.urlToWebViewOpen);

  let rawInput = $state("");
  let errorMsg = $state<string | null>(null);
  let opening = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    if (!open) return;
    opening = false;
    void tick().then(() => {
      inputEl?.focus();
    });
  });

  function closeModal() {
    if (opening) return;
    errorMsg = null;
    fetchFailureStore.closeUrlToWebViewModal();
  }

  async function handlePaste() {
    if (opening) return;
    try {
      const clip = await api.readClipboardText();
      if (clip && clip.trim()) {
        rawInput = clip.trim();
        errorMsg = null;
      }
    } catch {
      try {
        const text = await navigator.clipboard.readText();
        if (text.trim()) {
          rawInput = text.trim();
          errorMsg = null;
        }
      } catch {
      }
    }
  }

  async function handleSubmit(e?: SubmitEvent) {
    e?.preventDefault();
    if (opening) return;
    const classified = classifyUrlInput(rawInput);
    if (classified.kind !== "direct_link" || !/^https?:\/\//i.test(classified.url)) {
      errorMsg = t.urlToWebViewInvalid;
      return;
    }
    errorMsg = null;
    opening = true;
    const targetUrl = classified.url;
    fetchFailureStore.closeUrlToWebViewModal();
    const res = await fetchFailureStore.openDirectUrlInWebView(targetUrl);
    opening = false;
    if (!res.ok) {
      errorMsg = res.error || t.urlToWebViewInvalid;
      fetchFailureStore.openUrlToWebViewModal();
      return;
    }
    errorMsg = null;
    rawInput = "";
  }
</script>

<GlassDialog {open} onClose={closeModal}>
  <form onsubmit={(e) => void handleSubmit(e)} class="flex flex-col gap-3">
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Globe size={17} style="color: var(--text);" />
        <h2 class="text-[16px] font-bold" style="color: var(--text);">
          {t.urlToWebViewTitle}
        </h2>
      </div>
      <button
        type="button"
        onclick={closeModal}
        aria-label={t.cancel}
        class="flex h-8 w-8 items-center justify-center rounded-full"
        style="background-color: var(--chip-bg); color: var(--text);"
      >
        <X size={15} />
      </button>
    </div>

    <p class="text-[12.5px] leading-relaxed" style="color: var(--text-muted);">
      {t.urlToWebViewHint}
    </p>

    <div class="flex items-center gap-1.5">
      <input
        bind:this={inputEl}
        type="url"
        bind:value={rawInput}
        oninput={() => {
          errorMsg = null;
        }}
        placeholder="https://..."
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        class="h-10 min-w-0 flex-1 rounded-[12px] border px-3 text-[13px] outline-none"
        style="background-color: var(--surface-inset); border-color: {errorMsg ? '#dc2626' : 'var(--border)'}; color: var(--text);"
      />
      {#if rawInput.trim()}
        <button
          type="button"
          use:pressable
          onclick={() => {
            rawInput = "";
            errorMsg = null;
            inputEl?.focus();
          }}
          aria-label={t.cancel}
          class="press-spring flex h-10 w-10 shrink-0 items-center justify-center rounded-[12px] border"
          style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text-muted);"
        >
          <X size={15} />
        </button>
      {/if}
      <button
        type="button"
        use:pressable
        onclick={() => void handlePaste()}
        aria-label={t.urlToWebViewPasteBtn}
        title={t.urlToWebViewPasteBtn}
        class="btn-secondary press-spring flex h-10 shrink-0 items-center gap-1.5 rounded-[12px] px-3 text-[12px] font-semibold"
      >
        <ClipboardPaste size={14} />
        <span>{t.urlToWebViewPasteBtn}</span>
      </button>
    </div>

    {#if errorMsg}
      <p class="text-[12px] font-medium leading-snug" style="color: #dc2626;">
        {errorMsg}
      </p>
    {/if}

    <div class="flex justify-end gap-2 pt-1">
      <button
        type="button"
        use:pressable
        onclick={closeModal}
        class="btn-secondary press-spring h-10 rounded-[12px] px-4 text-[13px] font-semibold"
      >
        {t.cancel}
      </button>
      <button
        type="submit"
        use:pressable
        disabled={opening || !rawInput.trim()}
        class="btn-primary press-spring flex h-10 items-center gap-1.5 rounded-[12px] px-4 text-[13px] font-semibold disabled:opacity-45"
      >
        {#if opening}
          <Loader2 size={14} class="animate-spin" />
        {:else}
          <Globe size={14} />
        {/if}
        <span>{t.urlToWebViewOpenBtn}</span>
      </button>
    </div>
  </form>
</GlassDialog>
