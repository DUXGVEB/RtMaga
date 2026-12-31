<script lang="ts">
  import {
    AlertTriangle,
    ArrowLeftRight,
    Check,
    Download,
    Eye,
    EyeOff,
    KeyRound,
    Languages,
    Loader2,
    Lock,
    Plus,
    RefreshCw,
    Trash2,
    Unlock,
    X,
  } from "lucide-svelte";
  import {
    AI_PROVIDER_PRESETS,
    AI_SOURCE_LANG_OPTIONS,
    AI_TARGET_LANG_OPTIONS,
    formatLocalNmtPackLabel,
    getAiEngineReadinessIssue,
    isCloudProviderEngine,
  } from "../aiTranslateHelpers";
  import { api, formatAppError } from "../api";
  import {
    isAiEngineBlockedByBatterySaver,
    isBatterySaverActive,
  } from "../batterySaver";
  import { pressable } from "../motion";
  import { aiTranslateStore } from "../stores/aiTranslate.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type {
    EntityType,
    GlossaryEntry,
    LocalNmtPackId,
    ModelDownloadNetwork,
    PageRenderJson,
    ProviderModelInfo,
    ReadingDirection,
    TranslationEngineKind,
  } from "../types";
  import GlassSheet from "./GlassSheet.svelte";
  import LocalNmtPackPicker from "./LocalNmtPackPicker.svelte";
  import SquishSwitch from "./SquishSwitch.svelte";

  let {
    open,
    mode = "reader",
    mangaId,
    chapterUrl,
    currentPageToken,
    currentPageIndex,
    mangaTitle,
    currentRender,
    onClose,
    onRetranslateCurrent,
    onPrefsChanged,
  }: {
    open: boolean;
    mode?: "reader" | "webview";
    mangaId: number;
    chapterUrl: string;
    currentPageToken: string | null;
    currentPageIndex: number;
    mangaTitle: string | null;
    currentRender: PageRenderJson | null;
    onClose: () => void;
    onRetranslateCurrent: (forceRefresh: boolean) => void;
    onPrefsChanged: (forceOcr?: boolean) => void;
  } = $props();

  const t = $derived(settingsStore.t);
  const aiCfg = $derived(settingsStore.value.aiTranslation);
  const batterySaverOn = $derived(
    isBatterySaverActive(settingsStore.value.accessibility.batterySaver)
  );
  const isCloudEngine = $derived(isCloudProviderEngine(aiCfg.engine));
  const isLocalNmt = $derived(aiCfg.engine === "local_nmt");
  const isLocalSlm = $derived(aiCfg.engine === "local_slm");

  let sourceLang = $state("auto");
  let targetLang = $state("");
  let readingDirection = $state<ReadingDirection>("auto");
  let glossary = $state<GlossaryEntry[]>([]);
  let newSrc = $state("");
  let newDst = $state("");
  let newReading = $state("");
  let newAliases = $state("");
  let newType = $state<EntityType>("character");
  let newLocked = $state(false);
  let savingBake = $state(false);
  let loadedMangaId = $state<number | null>(null);
  let capsLoaded = $state(false);
  let showApiKey = $state(false);
  let fetchingModels = $state(false);
  let slmDraft = $state("");
  let slmBusy = $state(false);
  let liveModelsByProvider = $state<Record<string, ProviderModelInfo[]>>({});

  function currentCloudKey(): string {
    if (aiCfg.engine === "gemini") return aiCfg.geminiApiKey ?? "";
    if (aiCfg.engine === "groq") return aiCfg.groqApiKey ?? "";
    if (aiCfg.engine === "openrouter") return aiCfg.openrouterApiKey ?? "";
    return "";
  }

  function currentCloudModel(): string {
    if (aiCfg.engine === "gemini") return aiCfg.geminiModel;
    if (aiCfg.engine === "groq") return aiCfg.groqModel;
    if (aiCfg.engine === "openrouter") return aiCfg.openrouterModel;
    return "";
  }

  const mergedProviderModels = $derived.by(() => {
    if (!isCloudProviderEngine(aiCfg.engine)) return [] as Array<[string, string]>;
    const map = new Map<string, string>();
    for (const p of AI_PROVIDER_PRESETS[aiCfg.engine]) {
      map.set(p.id, `${p.label} (${p.badge})`);
    }
    for (const m of liveModelsByProvider[aiCfg.engine] ?? []) {
      if (!map.has(m.id)) {
        map.set(m.id, m.label || m.id);
      }
    }
    const cur = currentCloudModel();
    if (cur && !map.has(cur)) {
      map.set(cur, cur);
    }
    return Array.from(map.entries());
  });

  const readinessIssue = $derived(
    getAiEngineReadinessIssue(
      aiCfg,
      settingsStore.value.language,
      aiTranslateStore.downloadedNmtPacks,
      sourceLang,
      targetLang
    )
  );

  $effect(() => {
    if (!open) return;
    if (!capsLoaded) {
      capsLoaded = true;
      slmDraft = aiCfg.localSlmEndpoint ?? "";
      void aiTranslateStore.refreshCapabilities().then((caps) => {
        if (caps?.localSlmEndpoint) {
          slmDraft = caps.localSlmEndpoint;
        }
      });
    }
    sourceLang = aiCfg.sourceLang || "auto";
    targetLang = aiCfg.targetLang || "";
    readingDirection = aiCfg.readingDirection || "auto";
    if (loadedMangaId !== mangaId) {
      loadedMangaId = mangaId;
      void api
        .manageAiMangaGlossary("list", mangaId)
        .then((rows) => {
          glossary = rows;
        })
        .catch(() => {});
    }
  });

  async function persistSettingsNow() {
    try {
      await settingsStore.flush();
    } catch {
    }
  }

  async function savePrefs(nextSrc: string, nextDst: string, nextDir: ReadingDirection) {
    const needsFreshOcr = nextSrc !== sourceLang || nextDir !== readingDirection;
    sourceLang = nextSrc;
    targetLang = nextDst;
    readingDirection = nextDir;
    settingsStore.update((d) => {
      d.aiTranslation.sourceLang = nextSrc;
      d.aiTranslation.targetLang = nextDst;
      d.aiTranslation.readingDirection = nextDir;
    });
    try {
      await Promise.all([
        api.setMangaTranslationPrefs(mangaId, nextSrc, nextDst || null, nextDir),
        settingsStore.flush(),
      ]);
    } catch {
    }
    aiTranslateStore.invalidateChapterCache(chapterUrl);
    const nextIssue = getAiEngineReadinessIssue(
      settingsStore.value.aiTranslation,
      settingsStore.value.language,
      aiTranslateStore.downloadedNmtPacks,
      nextSrc,
      nextDst
    );
    if (!nextIssue) {
      onPrefsChanged(needsFreshOcr);
    }
  }

  function handleSwapLangs() {
    if (sourceLang === "auto") return;
    const effectiveTarget = targetLang || settingsStore.value.language;
    void savePrefs(effectiveTarget, sourceLang, readingDirection);
  }

  async function handleEngineChange(engine: TranslationEngineKind) {
    if (batterySaverOn && isAiEngineBlockedByBatterySaver(engine)) {
      return;
    }
    settingsStore.update((d) => {
      d.aiTranslation.engine = engine;
    });
    await persistSettingsNow();
    aiTranslateStore.invalidateChapterCache(chapterUrl);
    const nextIssue = getAiEngineReadinessIssue(
      settingsStore.value.aiTranslation,
      settingsStore.value.language,
      aiTranslateStore.downloadedNmtPacks,
      sourceLang,
      targetLang
    );
    if (!nextIssue) {
      onPrefsChanged(false);
    }
  }

  function handleCloudKeyInput(raw: string) {
    const clean = raw.trim() || null;
    settingsStore.update((d) => {
      if (d.aiTranslation.engine === "gemini") d.aiTranslation.geminiApiKey = clean;
      else if (d.aiTranslation.engine === "groq") d.aiTranslation.groqApiKey = clean;
      else if (d.aiTranslation.engine === "openrouter") d.aiTranslation.openrouterApiKey = clean;
    }, 250);
  }

  async function handleSaveCloudKey(triggerTranslate: boolean) {
    await persistSettingsNow();
    aiTranslateStore.invalidateChapterCache(chapterUrl);
    if (triggerTranslate && currentCloudKey().trim()) {
      if (mode === "reader" && !aiTranslateStore.enabled) {
        aiTranslateStore.setEnabled(true, chapterUrl);
      }
      onRetranslateCurrent(false);
    } else if (mode === "webview" && currentCloudKey().trim()) {
      onPrefsChanged(false);
    }
  }

  async function handleWebViewApplyAndTranslate() {
    await persistSettingsNow();
    aiTranslateStore.invalidateChapterCache(chapterUrl);
    onRetranslateCurrent(true);
  }

  async function handleCloudModelChange(raw: string) {
    const clean = raw.trim();
    if (!clean) return;
    settingsStore.update((d) => {
      if (d.aiTranslation.engine === "gemini") d.aiTranslation.geminiModel = clean;
      else if (d.aiTranslation.engine === "groq") d.aiTranslation.groqModel = clean;
      else if (d.aiTranslation.engine === "openrouter") d.aiTranslation.openrouterModel = clean;
    });
    await persistSettingsNow();
    aiTranslateStore.invalidateChapterCache(chapterUrl);
    if (!readinessIssue) {
      onPrefsChanged(false);
    }
  }

  async function handleFetchModels() {
    if (!isCloudProviderEngine(aiCfg.engine) || fetchingModels) return;
    const key = currentCloudKey().trim();
    if (!key) {
      toasts.push(t.aiMissingApiKeyHint, "error", 2600);
      return;
    }
    fetchingModels = true;
    try {
      await persistSettingsNow();
      const res = await api.fetchAiProviderModels(aiCfg.engine, key);
      liveModelsByProvider = {
        ...liveModelsByProvider,
        [aiCfg.engine]: res.liveModels,
      };
      if (res.keyValid) {
        toasts.push(t.aiKeyValidToast, "success", 2200);
      }
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3200);
    } finally {
      fetchingModels = false;
    }
  }

  async function handleDownloadNetworkChange(nextNet: ModelDownloadNetwork) {
    settingsStore.update((d) => {
      d.aiTranslation.modelDownloadNetwork = nextNet;
    });
    await persistSettingsNow();
  }

  async function handleSelectLocalNmtPack(packId: LocalNmtPackId) {
    settingsStore.update((d) => {
      d.aiTranslation.localNmtModel = packId;
    });
    await persistSettingsNow();
    aiTranslateStore.invalidateChapterCache(chapterUrl);
    const nextIssue = getAiEngineReadinessIssue(
      settingsStore.value.aiTranslation,
      settingsStore.value.language,
      aiTranslateStore.downloadedNmtPacks,
      sourceLang,
      targetLang
    );
    if (!nextIssue && (mode === "webview" || aiTranslateStore.enabled)) {
      onPrefsChanged(false);
    }
  }

  function handleLocalNmtPackReady() {
    aiTranslateStore.invalidateChapterCache(chapterUrl);
    const nextIssue = getAiEngineReadinessIssue(
      settingsStore.value.aiTranslation,
      settingsStore.value.language,
      aiTranslateStore.downloadedNmtPacks,
      sourceLang,
      targetLang
    );
    if (!nextIssue && (mode === "webview" || aiTranslateStore.enabled)) {
      onPrefsChanged(false);
    }
  }

  async function handleSaveSlmEndpoint() {
    if (slmBusy) return;
    slmBusy = true;
    try {
      const st = await api.manageLocalSlmModel("set_endpoint", slmDraft.trim() || null);
      settingsStore.update((d) => {
        d.aiTranslation.localSlmEndpoint = st.endpoint;
      });
      aiTranslateStore.invalidateChapterCache(chapterUrl);
      toasts.push(st.detail, "info", 2200);
      if (st.ready && (mode === "webview" || aiTranslateStore.enabled)) {
        onPrefsChanged(false);
      }
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3200);
    } finally {
      slmBusy = false;
    }
  }

  function entityTypeLabel(kind: EntityType): string {
    if (kind === "place") return t.aiGlossaryTypePlace;
    if (kind === "structure") return t.aiGlossaryTypeStructure;
    if (kind === "organization") return t.aiGlossaryTypeOrg;
    if (kind === "other") return t.aiGlossaryTypeOther;
    return t.aiGlossaryTypeCharacter;
  }

  function startEditGlossary(entry: GlossaryEntry) {
    newSrc = entry.source;
    newDst = entry.target ?? "";
    newReading = entry.reading ?? "";
    newAliases = entry.aliases.join(", ");
    newType = entry.type;
    newLocked = entry.locked;
  }

  async function handleAddGlossary() {
    const src = newSrc.trim();
    if (!src) return;
    const dst = newDst.trim() || null;
    const reading = newReading.trim() || null;
    const aliases = newAliases
      .split(/[,、]/)
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    try {
      glossary = await api.manageAiMangaGlossary(
        "upsert",
        mangaId,
        src,
        dst,
        aliases,
        reading,
        newType,
        newLocked
      );
      newSrc = "";
      newDst = "";
      newReading = "";
      newAliases = "";
      newType = "character";
      newLocked = false;
      aiTranslateStore.invalidateChapterCache(chapterUrl);
      if (mode === "webview" && !readinessIssue) {
        onPrefsChanged(false);
      }
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 2800);
    }
  }

  async function handleToggleGlossaryLock(entry: GlossaryEntry) {
    try {
      glossary = await api.manageAiMangaGlossary(
        "set_locked",
        mangaId,
        entry.source,
        null,
        null,
        null,
        null,
        !entry.locked
      );
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 2800);
    }
  }

  async function handleDeleteGlossary(termSrc: string) {
    try {
      glossary = await api.manageAiMangaGlossary("delete", mangaId, termSrc, null);
      aiTranslateStore.invalidateChapterCache(chapterUrl);
      if (mode === "webview" && !readinessIssue) {
        onPrefsChanged(false);
      }
    } catch {
    }
  }

  async function handleBakeSave() {
    if (!currentPageToken || !currentRender || savingBake) return;
    savingBake = true;
    try {
      await api.bakeTranslatedPageImage(
        currentPageToken,
        currentRender,
        mangaTitle,
        currentPageIndex
      );
      toasts.push(t.aiSavedTranslatedToast, "success", 2200);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3200);
    } finally {
      savingBake = false;
    }
  }
</script>
<GlassSheet {open} {onClose}>
  <div class="flex max-h-[82vh] flex-col gap-3 overflow-y-auto px-4 pt-1 pb-4">
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Languages size={17} style="color: var(--text);" />
        <span class="text-[15px] font-bold" style="color: var(--text);">
          {t.aiTranslateTitle}
        </span>
      </div>
      <button
        type="button"
        onclick={onClose}
        aria-label={t.cancel}
        class="flex h-8 w-8 items-center justify-center rounded-full"
        style="background-color: var(--chip-bg); color: var(--text);"
      >
        <X size={15} />
      </button>
    </div>

    {#if mode === "reader"}
      <div class="card-surface flex items-center justify-between gap-3 px-4 py-3">
        <div class="min-w-0">
          <div class="text-[14px] font-semibold" style="color: var(--text);">
            {t.aiTranslateEnable}
          </div>
          {#if currentRender?.fallbackUsed}
            <div class="text-[11px] font-medium" style="color: #d97706;">
              {t.aiFallbackNotice}
            </div>
          {/if}
          {#if currentRender?.glossaryWarnings && currentRender.glossaryWarnings.length > 0}
            <div class="flex items-center gap-1 text-[11px] font-medium" style="color: #d97706;">
              <AlertTriangle size={12} class="shrink-0" />
              <span class="truncate">
                {t.aiGlossaryMissingWarning(
                  Array.from(
                    new Set(currentRender.glossaryWarnings.map((w) => w.expectedTarget))
                  ).join(", ")
                )}
              </span>
            </div>
          {/if}
        </div>
        <SquishSwitch
          size="sm"
          checked={aiTranslateStore.enabled}
          ariaLabel={t.aiTranslateEnable}
          onchange={(checked) => {
            if (checked && readinessIssue) {
              toasts.push(
                readinessIssue.kind === "missing_api_key"
                  ? t.aiMissingApiKeyHint
                  : readinessIssue.kind === "missing_local_nmt"
                    ? t.aiMissingLocalPackHint(
                        formatLocalNmtPackLabel(readinessIssue.missingPackId)
                      )
                    : t.aiLocalSlmEndpointLabel,
                "error",
                3000
              );
              return;
            }
            aiTranslateStore.setEnabled(checked, chapterUrl);
            if (checked) {
              onRetranslateCurrent(false);
            }
          }}
        />
      </div>
    {/if}

    <div class="card-surface flex flex-col gap-2.5 p-3.5">
      <div class="grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-end gap-2">
        <label class="flex min-w-0 flex-col gap-1">
          <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
            {t.aiSourceLangLabel}
          </span>
          <select
            value={sourceLang}
            onchange={(e) => void savePrefs(e.currentTarget.value, targetLang, readingDirection)}
            class="h-10 w-full min-w-0 truncate rounded-[11px] border py-0 pr-7 pl-2.5 text-[12.5px] font-semibold outline-none"
            style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
          >
            {#each AI_SOURCE_LANG_OPTIONS as opt (opt.code)}
              <option value={opt.code}>{opt.code === "auto" ? t.aiLangAuto : opt.label}</option>
            {/each}
          </select>
        </label>

        <button
          type="button"
          use:pressable
          disabled={sourceLang === "auto"}
          onclick={handleSwapLangs}
          aria-label={t.aiSwapLangs}
          class="press-spring flex h-10 w-10 items-center justify-center rounded-[11px] border disabled:opacity-40"
          style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
        >
          <ArrowLeftRight size={15} />
        </button>

        <label class="flex min-w-0 flex-col gap-1">
          <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
            {t.aiTargetLangLabel}
          </span>
          <select
            value={targetLang}
            onchange={(e) => void savePrefs(sourceLang, e.currentTarget.value, readingDirection)}
            class="h-10 w-full min-w-0 truncate rounded-[11px] border py-0 pr-7 pl-2.5 text-[12.5px] font-semibold outline-none"
            style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
          >
            <option value="">{t.aiTargetFollowApp} ({settingsStore.value.language})</option>
            {#each AI_TARGET_LANG_OPTIONS as opt (opt.code)}
              <option value={opt.code}>{opt.label}</option>
            {/each}
          </select>
        </label>
      </div>

      <div class="grid grid-cols-2 gap-2">
        <label class="flex min-w-0 flex-col gap-1">
          <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
            {t.aiTranslateEngineLabel}
          </span>
          <select
            value={aiCfg.engine}
            onchange={(e) => void handleEngineChange(e.currentTarget.value as TranslationEngineKind)}
            class="h-10 w-full min-w-0 truncate rounded-[11px] border py-0 pr-7 pl-2.5 text-[12.5px] font-semibold outline-none"
            style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
          >
            <option value="google_translate" disabled={batterySaverOn}>{t.aiEngineGoogle}</option>
            <option value="local_nmt">{t.aiEngineLocalNmt}</option>
            <option value="local_slm" disabled={batterySaverOn}>{t.aiEngineLocalSlm}</option>
            <option value="gemini" disabled={batterySaverOn}>{t.aiEngineGemini}</option>
            <option value="groq" disabled={batterySaverOn}>{t.aiEngineGroq}</option>
            <option value="openrouter" disabled={batterySaverOn}>{t.aiEngineOpenRouter}</option>
          </select>
        </label>

        <label class="flex min-w-0 flex-col gap-1">
          <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
            {t.aiDirectionLabel}
          </span>
          <select
            value={readingDirection}
            onchange={(e) =>
              void savePrefs(sourceLang, targetLang, e.currentTarget.value as ReadingDirection)}
            class="h-10 w-full min-w-0 truncate rounded-[11px] border py-0 pr-7 pl-2.5 text-[12.5px] font-semibold outline-none"
            style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
          >
            <option value="auto">{t.aiDirectionAuto}</option>
            <option value="rtl">{t.aiDirectionRtl}</option>
            <option value="ltr">{t.aiDirectionLtr}</option>
          </select>
        </label>
      </div>

      {#if isCloudEngine}
        <div
          class="flex flex-col gap-2 rounded-[12px] border p-2.5"
          style="background-color: var(--surface-inset); border-color: {readinessIssue?.kind === 'missing_api_key' ? '#d97706' : 'var(--border)'};"
        >
          <div class="flex items-center justify-between gap-2">
            <span class="flex items-center gap-1.5 text-[11.5px] font-bold" style="color: var(--text);">
              <KeyRound size={13} />
              <span>{t.aiApiKeyLabel}</span>
            </span>
            {#if readinessIssue?.kind === "missing_api_key"}
              <span class="flex items-center gap-1 text-[11px] font-semibold" style="color: #d97706;">
                <AlertTriangle size={12} />
                <span>{t.aiApiKeyPlaceholder}</span>
              </span>
            {:else}
              <span class="flex items-center gap-1 text-[11px] font-semibold" style="color: #16a34a;">
                <Check size={12} />
                <span>{t.aiDownloadedBadge}</span>
              </span>
            {/if}
          </div>

          <div class="flex items-center gap-1.5">
            <input
              type={showApiKey ? "text" : "password"}
              value={currentCloudKey()}
              oninput={(e) => handleCloudKeyInput(e.currentTarget.value)}
              onblur={() => void handleSaveCloudKey(false)}
              placeholder={t.aiApiKeyPlaceholder}
              autocomplete="off"
              autocapitalize="off"
              spellcheck={false}
              class="h-9 min-w-0 flex-1 rounded-[10px] border px-2.5 text-[12px] outline-none"
              style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
            />
            <button
              type="button"
              use:pressable
              onclick={() => {
                showApiKey = !showApiKey;
              }}
              aria-label={t.aiApiKeyLabel}
              class="press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px] border"
              style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
            >
              {#if showApiKey}
                <EyeOff size={14} />
              {:else}
                <Eye size={14} />
              {/if}
            </button>
          </div>

          <div class="flex items-center gap-1.5">
            <select
              value={currentCloudModel()}
              onchange={(e) => void handleCloudModelChange(e.currentTarget.value)}
              aria-label={t.aiModelPresetLabel}
              class="h-9 min-w-0 flex-1 truncate rounded-[10px] border py-0 pr-7 pl-2.5 text-[12px] font-semibold outline-none"
              style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
            >
              {#each mergedProviderModels as [id, label] (id)}
                <option value={id}>{label}</option>
              {/each}
            </select>
            <button
              type="button"
              use:pressable
              disabled={fetchingModels || !currentCloudKey().trim()}
              onclick={() => void handleFetchModels()}
              class="btn-secondary press-spring flex h-9 shrink-0 items-center gap-1 rounded-[10px] px-2.5 text-[11.5px] font-semibold disabled:opacity-45"
            >
              {#if fetchingModels}
                <Loader2 size={12} class="animate-spin" />
              {:else}
                <RefreshCw size={12} />
              {/if}
              <span>{t.aiModelPresetLabel}</span>
            </button>
          </div>

          {#if currentCloudKey().trim()}
            {#if mode === "reader"}
              <button
                type="button"
                use:pressable
                onclick={() => void handleSaveCloudKey(true)}
                class="btn-primary press-spring flex h-8 w-full items-center justify-center gap-1.5 rounded-[10px] text-[12px] font-semibold"
              >
                <Check size={13} />
                <span>{t.aiApplyKeyAndTranslateBtn}</span>
              </button>
            {/if}
          {:else}
            <div class="text-[11px] leading-snug" style="color: var(--text-muted);">
              {t.aiMissingApiKeyHint}
            </div>
          {/if}
        </div>
      {/if}

      {#if isLocalNmt}
        <div
          class="flex flex-col gap-2 rounded-[12px] border p-2.5"
          style="background-color: var(--surface-inset); border-color: {readinessIssue?.kind === 'missing_local_nmt' ? '#d97706' : 'var(--border)'};"
        >
          {#if readinessIssue?.kind === "missing_local_nmt"}
            <div class="text-[11px] font-medium" style="color: #d97706;">
              {t.aiMissingLocalPackHint(formatLocalNmtPackLabel(readinessIssue.missingPackId))}
            </div>
          {/if}
          <LocalNmtPackPicker
            selectedModel={aiCfg.localNmtModel}
            downloadNetwork={aiCfg.modelDownloadNetwork}
            language={settingsStore.value.language}
            {t}
            compact={true}
            onSelectModel={handleSelectLocalNmtPack}
            onChangeNetwork={handleDownloadNetworkChange}
            onPackReady={handleLocalNmtPackReady}
          />
        </div>
      {/if}

      {#if isLocalSlm}
        <div
          class="flex flex-col gap-2 rounded-[12px] border p-2.5"
          style="background-color: var(--surface-inset); border-color: var(--border);"
        >
          <span class="text-[11.5px] font-bold" style="color: var(--text);">
            {t.aiLocalSlmEndpointLabel}
          </span>
          <div class="flex items-center gap-1.5">
            <input
              type="url"
              bind:value={slmDraft}
              placeholder="http://127.0.0.1:8080/v1/chat/completions"
              aria-label={t.aiLocalSlmEndpointLabel}
              class="h-9 min-w-0 flex-1 rounded-[10px] border px-2.5 text-[12px] outline-none"
              style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
            />
            <button
              type="button"
              use:pressable
              disabled={slmBusy}
              onclick={() => void handleSaveSlmEndpoint()}
              class="btn-primary press-spring h-9 shrink-0 rounded-[10px] px-3 text-[11.5px] font-semibold disabled:opacity-45"
            >
              {t.aiLocalSlmSaveBtn}
            </button>
          </div>
        </div>
      {/if}

      {#if mode === "webview"}
        <button
          type="button"
          use:pressable
          disabled={Boolean(readinessIssue)}
          onclick={() => void handleWebViewApplyAndTranslate()}
          class="btn-primary press-spring mt-1 flex h-10 w-full items-center justify-center gap-1.5 rounded-[11px] px-3 text-[12.5px] font-semibold disabled:opacity-45"
        >
          <RefreshCw size={13} class="shrink-0" />
          <span class="truncate">{t.aiApplyKeyAndTranslateBtn}</span>
        </button>
      {:else}
        <div class="grid grid-cols-3 gap-1.5 pt-1">
          <button
            type="button"
            use:pressable
            disabled={Boolean(readinessIssue)}
            onclick={() => {
              if (!aiTranslateStore.enabled) {
                aiTranslateStore.setEnabled(true, chapterUrl);
              }
              onRetranslateCurrent(true);
            }}
            class="btn-secondary press-spring flex h-9 min-w-0 items-center justify-center gap-1 rounded-[11px] px-1.5 text-[11px] font-semibold disabled:opacity-45"
          >
            <RefreshCw size={12} class="shrink-0" />
            <span class="truncate">{t.aiRetranslatePageBtn}</span>
          </button>

          <button
            type="button"
            use:pressable
            onclick={() => aiTranslateStore.togglePeekOriginal()}
            class="press-spring flex h-9 min-w-0 items-center justify-center gap-1 rounded-[11px] border px-1.5 text-[11px] font-semibold"
            style={aiTranslateStore.peekOriginal
              ? "background-color: var(--primary-fill); border-color: var(--primary-fill); color: var(--primary-fg);"
              : "background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"}
          >
            {#if aiTranslateStore.peekOriginal}
              <EyeOff size={12} class="shrink-0" />
            {:else}
              <Eye size={12} class="shrink-0" />
            {/if}
            <span class="truncate">{t.aiPeekOriginalBtn}</span>
          </button>

          <button
            type="button"
            use:pressable
            disabled={!currentRender || !currentPageToken || savingBake}
            onclick={() => void handleBakeSave()}
            class="btn-primary press-spring flex h-9 min-w-0 items-center justify-center gap-1 rounded-[11px] px-1.5 text-[11px] font-semibold disabled:opacity-45"
          >
            <Download size={12} class="shrink-0" />
            <span class="truncate">{t.aiSaveTranslatedPageBtn}</span>
          </button>
        </div>
      {/if}
    </div>

    <div class="card-surface flex flex-col gap-2 p-3.5">
      <div class="flex items-center justify-between gap-2">
        <span class="text-[12px] font-bold" style="color: var(--text);">
          {t.aiGlossaryTitle} ({glossary.length})
        </span>
        <select
          bind:value={newType}
          aria-label={t.aiGlossaryTitle}
          class="h-7 rounded-[8px] border px-2 text-[11px] font-semibold outline-none"
          style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
        >
          <option value="character">{t.aiGlossaryTypeCharacter}</option>
          <option value="place">{t.aiGlossaryTypePlace}</option>
          <option value="structure">{t.aiGlossaryTypeStructure}</option>
          <option value="organization">{t.aiGlossaryTypeOrg}</option>
          <option value="other">{t.aiGlossaryTypeOther}</option>
        </select>
      </div>
      <div class="flex items-center gap-1.5">
        <input
          type="text"
          bind:value={newSrc}
          placeholder={t.aiGlossarySrcPlaceholder}
          class="h-9 min-w-0 flex-1 rounded-[10px] border px-2.5 text-[12px] outline-none"
          style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
        />
        <input
          type="text"
          bind:value={newDst}
          placeholder={t.aiGlossaryDstPlaceholder}
          class="h-9 min-w-0 flex-1 rounded-[10px] border px-2.5 text-[12px] outline-none"
          style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
        />
        <button
          type="button"
          use:pressable
          onclick={() => {
            newLocked = !newLocked;
          }}
          aria-label={t.aiGlossaryLockLabel}
          class="press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px] border"
          style={newLocked
            ? "background-color: var(--primary-fill); border-color: var(--primary-fill); color: var(--primary-fg);"
            : "background-color: var(--surface-inset); border-color: var(--border); color: var(--text-muted);"}
        >
          {#if newLocked}
            <Lock size={14} />
          {:else}
            <Unlock size={14} />
          {/if}
        </button>
        <button
          type="button"
          use:pressable
          onclick={() => void handleAddGlossary()}
          aria-label={t.aiGlossaryAddBtn}
          class="btn-primary press-spring flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px]"
        >
          <Plus size={15} />
        </button>
      </div>
      <div class="flex items-center gap-1.5">
        <input
          type="text"
          bind:value={newReading}
          placeholder={t.aiGlossaryReadingPlaceholder}
          class="h-8 min-w-0 flex-1 rounded-[9px] border px-2.5 text-[11.5px] outline-none"
          style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
        />
        <input
          type="text"
          bind:value={newAliases}
          placeholder={t.aiGlossaryAliasesPlaceholder}
          class="h-8 min-w-0 flex-1 rounded-[9px] border px-2.5 text-[11.5px] outline-none"
          style="background-color: var(--surface-inset); border-color: var(--border); color: var(--text);"
        />
      </div>
      {#if glossary.length > 0}
        <div class="flex max-h-40 flex-col gap-1 overflow-y-auto pt-1">
          {#each glossary as entry (entry.source)}
            <div
              class="flex items-center justify-between gap-2 rounded-[9px] px-2.5 py-1.5 text-[12px]"
              style="background-color: var(--surface-inset);"
            >
              <button
                type="button"
                onclick={() => startEditGlossary(entry)}
                class="min-w-0 flex-1 text-left"
              >
                <div class="flex items-center gap-1.5">
                  <span class="truncate font-medium" style="color: var(--text);">
                    {entry.source} → {entry.target ?? t.aiGlossaryPendingBadge}
                  </span>
                  <span
                    class="shrink-0 rounded px-1 py-0.5 text-[9.5px] font-semibold"
                    style={entry.target === null
                      ? "background-color: rgba(217, 119, 6, 0.16); color: #d97706;"
                      : "background-color: var(--surface); color: var(--text-muted);"}
                  >
                    {entry.target === null ? t.aiGlossaryPendingBadge : entityTypeLabel(entry.type)}
                  </span>
                </div>
                {#if entry.aliases.length > 0 || entry.reading}
                  <div class="truncate text-[10.5px]" style="color: var(--text-muted);">
                    {#if entry.reading}{entry.reading}{/if}{#if entry.reading && entry.aliases.length > 0} · {/if}{#if entry.aliases.length > 0}{entry.aliases.join(", ")}{/if}
                  </div>
                {/if}
              </button>
              <button
                type="button"
                onclick={() => void handleToggleGlossaryLock(entry)}
                aria-label={t.aiGlossaryLockLabel}
                style={entry.locked ? "color: var(--primary-fill);" : "color: var(--text-muted);"}
              >
                {#if entry.locked}
                  <Lock size={13} />
                {:else}
                  <Unlock size={13} />
                {/if}
              </button>
              <button
                type="button"
                onclick={() => void handleDeleteGlossary(entry.source)}
                aria-label={t.aiDeletePackBtn}
                style="color: var(--text-muted);"
              >
                <Trash2 size={13} />
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</GlassSheet>
