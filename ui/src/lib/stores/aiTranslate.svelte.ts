import { api, formatAppError } from "../api";
import { AiJobScheduler, shouldTriggerOfflineNmtPrompt, type AiJobPriority } from "../aiScheduler";
import type {
  AiDownloadProgressEvent,
  AiModelEntryView,
  AiNmtPackView,
  AiStatusView,
  GlossaryEntryView,
  Language,
  NewCharacterCandidate,
  PageAiResultView,
  ReadingLayoutMode,
  SeriesContextView,
  TranslationEngine,
  TranslationModelTier,
} from "../types";
import { settingsStore } from "./settings.svelte";
import { toasts } from "./toast.svelte";

const MAX_RAM_PAGE_CACHE = 24;
const DEFAULT_TIER2_REQUIRED_BYTES = 1_455_437_792;

const FALLBACK_STATUS: AiStatusView = {
  activeTier: "lite",
  platform: "other",
  storageDir: "",
  tier1Ready: true,
  tier2Supported: true,
  tier2Ready: false,
  downloading: false,
  vulkanSupported: false,
  loadedInMemory: false,
  activeJobs: 0,
  models: [
    {
      tier: "lite",
      id: "tier1-lite",
      displayName: "Lite (Built-in)",
      status: "ready",
      installedBytes: 6_298_800,
      requiredBytes: 6_298_800,
      ready: true,
      bundled: true,
      accelerator: "CPU",
    },
    {
      tier: "qwen3_vl_2b",
      id: "qwen3-vl-2b",
      displayName: "Qwen3-VL-2B (High Accuracy)",
      status: "not_downloaded",
      installedBytes: 0,
      requiredBytes: DEFAULT_TIER2_REQUIRED_BYTES,
      ready: false,
      bundled: false,
      accelerator: "Vulkan",
    },
  ],
  nmtPacks: [],
};

function isNmtAssetId(assetId: string | null | undefined): boolean {
  if (!assetId) return false;
  return assetId.startsWith("opus-mt-") || assetId.startsWith("mlkit-");
}

class AiTranslateStore {
  status = $state<AiStatusView | null>(null);
  loadingStatus = $state(false);
  downloadProgress = $state<AiDownloadProgressEvent | null>(null);
  busyAction = $state<"tier" | "download" | "pause" | "cancel" | "delete" | null>(null);
  downloadingNmtPackId = $state<string | null>(null);
  lastError = $state<string | null>(null);
  private lastErrorToastAt = 0;
  private lastErrorToastMsg = "";

  firstUseModalOpen = $state(false);
  pendingEnableMode = $state<"translate" | "bubble" | null>(null);
  missingNmtPrompt = $state<{ packs: AiNmtPackView[]; retryToken: string } | null>(null);
  translationPaused = $state(false);
  lastEffectiveEngine = $state<TranslationEngine | null>(null);
  lastFallbackFromAiLocal = $state(false);

  peekOriginal = $state(false);
  generation = 0;
  /** Incremented only on explicit user config changes (engine/tier/lang/resume) to avoid $effect loops with cancelJobs(). */
  configVersion = $state(0);
  pageCache = $state<Record<string, PageAiResultView>>({});
  inFlightPages = $state<Record<string, boolean>>({});
  pageErrors = $state<Record<string, string>>({});
  pageMissingPacks = $state<Record<string, AiNmtPackView[]>>({});

  seriesContext = $state<SeriesContextView | null>(null);
  glossaryEntries = $state<GlossaryEntryView[]>([]);
  pendingNewCharacters = $state<NewCharacterCandidate[]>([]);
  loadingSeriesContext = $state(false);
  private autoRescannedSeries = new Set<number>();

  private initialized = false;
  private inFlightPromises = new Map<string, Promise<PageAiResultView | null>>();
  private completedKeys = new Set<string>();
  private cacheOrder: string[] = [];
  private purgePromise: Promise<void> | null = null;
  private cancelJobsPromise: Promise<void> | null = null;
  private dismissedNmtPromptSig = "";
  private scheduler = new AiJobScheduler({
    maxConcurrent: 1,
    onCancelBackendJobs: () => {
      const p = api.aiCancelJobs().then(
        () => undefined,
        () => undefined
      );
      this.cancelJobsPromise = p;
      void p.finally(() => {
        if (this.cancelJobsPromise === p) {
          this.cancelJobsPromise = null;
        }
      });
    },
  });

  activeTier = $derived<TranslationModelTier>(
    this.status?.activeTier ?? settingsStore.value.accessibility.translationModelTier ?? "lite"
  );

  activeEngine = $derived<TranslationEngine>(
    this.status?.activeEngine ?? settingsStore.value.accessibility.translationEngine ?? "gg_translate"
  );

  effectiveTargetLang = $derived<Language>(
    settingsStore.value.accessibility.translationTargetLang ?? settingsStore.value.language
  );

  tier1Ready = $derived(this.status?.tier1Ready ?? true);
  ocrReady = $derived(this.status?.ocrReady ?? this.tier1Ready);
  tier2Supported = $derived(this.status?.tier2Supported ?? true);
  tier2Ready = $derived(this.status?.tier2Ready ?? false);
  effectiveEngine = $derived<TranslationEngine>(this.activeEngine);
  isFallbackToGg = $derived(false);
  nmtPacks = $derived<AiNmtPackView[]>(this.status?.nmtPacks ?? []);

  downloading = $derived(
    Boolean(this.status?.downloading) || this.busyAction === "download"
  );

  tier2PartialBytes = $derived(this.status?.tier2PartialBytes ?? 0);

  downloadPaused = $derived(
    !this.tier2Ready &&
      !this.downloading &&
      (Boolean(this.status?.downloadPaused) || this.tier2PartialBytes > 0)
  );

  isDownloadingNmtPack = $derived(
    Boolean(this.downloadingNmtPackId) || isNmtAssetId(this.downloadProgress?.assetId)
  );

  liteModel = $derived<AiModelEntryView | null>(
    this.status?.models?.find((m) => m.tier === "lite") ?? FALLBACK_STATUS.models[0]
  );

  tier2Model = $derived<AiModelEntryView | null>(
    this.status?.models?.find((m) => m.tier === "qwen3_vl_2b") ?? FALLBACK_STATUS.models[1]
  );

  isTranslating = $derived(Object.keys(this.inFlightPages).length > 0);

  async init() {
    if (this.initialized) return;
    this.initialized = true;
    await this.refreshStatus();
    try {
      await api.onAiDownloadProgress((ev) => {
        if (
          ev.stage === "completed" ||
          ev.stage === "paused" ||
          ev.stage === "cancelled" ||
          ev.stage === "failed"
        ) {
          this.downloadProgress = null;
          this.downloadingNmtPackId = null;
          void this.refreshStatus();
        } else {
          this.downloadProgress = ev;
          if (isNmtAssetId(ev.assetId)) {
            this.downloadingNmtPackId = ev.assetId;
          }
        }
      });
    } catch {
      // Outside Tauri runtime.
    }
    try {
      await api.onSettingsChanged((nextSettings) => {
        const nextTier = nextSettings.accessibility.translationModelTier;
        const nextEngine = nextSettings.accessibility.translationEngine ?? "gg_translate";
        if (
          this.status &&
          (nextTier !== this.status.activeTier || nextEngine !== this.status.activeEngine)
        ) {
          this.lastEffectiveEngine = null;
          this.lastFallbackFromAiLocal = false;
          this.configVersion += 1;
          void this.refreshStatus();
        }
      });
    } catch {
      // Outside Tauri runtime.
    }
  }

  async refreshStatus(): Promise<AiStatusView> {
    this.loadingStatus = true;
    try {
      const next = await api.aiGetStatus();
      this.status = next;
      if (!next.downloading) {
        this.downloadProgress = null;
        this.downloadingNmtPackId = null;
      }
      return next;
    } catch {
      if (!this.status) {
        this.status = structuredClone(FALLBACK_STATUS);
      }
      return this.status;
    } finally {
      this.loadingStatus = false;
    }
  }

  clearLastError() {
    this.lastError = null;
  }

  setPeekOriginal(next: boolean) {
    this.peekOriginal = next;
  }

  togglePeekOriginal() {
    this.peekOriginal = !this.peekOriginal;
  }

  setTargetLanguage(lang: Language | null) {
    this.dismissedNmtPromptSig = "";
    this.missingNmtPrompt = null;
    this.pageErrors = {};
    this.pageMissingPacks = {};
    this.generation += 1;
    this.configVersion += 1;
    settingsStore.update((d) => {
      d.accessibility.translationTargetLang = lang;
    });
  }

  private glossaryFingerprint(): string {
    if (this.glossaryEntries.length === 0) return "0";
    let hash = 2166136261;
    for (const g of this.glossaryEntries) {
      const part = `${g.charId}|${g.rawName}|${g.translatedName}|${g.pronouns}|${g.approved ? 1 : 0};`;
      for (let i = 0; i < part.length; i += 1) {
        hash ^= part.charCodeAt(i);
        hash = Math.imul(hash, 16777619);
      }
    }
    return (hash >>> 0).toString(16);
  }

  private cacheKey(pageToken: string, detectOnly: boolean, engineOverride?: TranslationEngine | null): string {
    const lang = this.effectiveTargetLang;
    const engine = engineOverride ?? this.activeEngine;
    const gHash = this.glossaryFingerprint();
    const contextHash =
      engine === "ai_local"
        ? `${this.seriesContext?.updatedAt ?? 0}:${gHash}`
        : gHash;
    return `${pageToken}|${engine}|${contextHash}|${lang}|${detectOnly ? "d" : "t"}`;
  }

  private putCache(key: string, result: PageAiResultView) {
    const nextCache = { ...this.pageCache, [key]: result };
    this.cacheOrder = [...this.cacheOrder.filter((k) => k !== key), key];
    while (this.cacheOrder.length > MAX_RAM_PAGE_CACHE) {
      const oldest = this.cacheOrder.shift();
      if (oldest) {
        delete nextCache[oldest];
        this.completedKeys.delete(oldest);
      }
    }
    this.pageCache = nextCache;
  }

  private clearRamCache() {
    this.pageCache = {};
    this.inFlightPages = {};
    this.pageErrors = {};
    this.pageMissingPacks = {};
    this.inFlightPromises.clear();
    this.completedKeys.clear();
    this.cacheOrder = [];
  }

  private clearPageError(pageToken: string) {
    if (this.pageErrors[pageToken]) {
      const next = { ...this.pageErrors };
      delete next[pageToken];
      this.pageErrors = next;
    }
  }

  private clearPageMissingPacks(pageToken: string) {
    if (this.pageMissingPacks[pageToken]) {
      const next = { ...this.pageMissingPacks };
      delete next[pageToken];
      this.pageMissingPacks = next;
    }
  }

  getPageResult(pageToken: string): PageAiResultView | null {
    const fullKey = this.cacheKey(pageToken, false);
    if (this.pageCache[fullKey]) return this.pageCache[fullKey];
    const detectKey = this.cacheKey(pageToken, true);
    if (this.pageCache[detectKey]) return this.pageCache[detectKey];
    return null;
  }

  getPageError(pageToken: string): string | null {
    if (!pageToken) return null;
    return this.pageErrors[pageToken] ?? null;
  }

  getPageMissingPacks(pageToken: string): AiNmtPackView[] {
    if (!pageToken) return [];
    return this.pageMissingPacks[pageToken] ?? [];
  }

  isPageLoading(pageToken: string): boolean {
    return Boolean(this.inFlightPages[pageToken]);
  }

  requestToggleTranslation(next: boolean) {
    if (next) {
      this.translationPaused = false;
      this.dismissedNmtPromptSig = "";
      this.missingNmtPrompt = null;
      this.lastError = null;
      // v4.1.0 Dual-Engine: enabling GG Translate (or AI Local with automatic GG fallback)
      // starts immediately without blocking on legacy OPUS-MT / first-use modals.
      settingsStore.update((d) => {
        d.accessibility.firstAiPromptSeen = true;
        d.accessibility.aiTranslationOverlay = true;
      });
      this.configVersion += 1;
      void this.refreshStatus();
      return;
    }

    this.peekOriginal = false;
    this.missingNmtPrompt = null;
    settingsStore.update((d) => {
      d.accessibility.aiTranslationOverlay = false;
    });
    void this.disableAndPurge();
  }

  requestToggleBubbleZoom(next: boolean) {
    if (next) {
      this.translationPaused = false;
      this.lastError = null;
    }
    settingsStore.update((d) => {
      d.accessibility.bubbleAutoZoom = next;
    });
    if (next) {
      this.configVersion += 1;
      void this.refreshStatus();
    } else if (!settingsStore.value.accessibility.aiTranslationOverlay) {
      void this.disableAndPurge();
    }
  }

  dismissFirstUseModal() {
    this.firstUseModalOpen = false;
    this.pendingEnableMode = null;
    this.translationPaused = true;
    this.cancelJobs();
  }

  openMissingNmtPromptForPage(_pageToken: string) {
    // Legacy OPUS-MT prompt disabled in v4.1.0 Dual-Engine mode.
  }

  dismissMissingNmtPrompt() {
    if (this.missingNmtPrompt) {
      this.dismissedNmtPromptSig = this.missingNmtPrompt.packs.map((p) => p.id).sort().join(",");
    }
    this.missingNmtPrompt = null;
    this.translationPaused = true;
    this.cancelJobs();
  }

  resumeTranslation() {
    this.translationPaused = false;
    this.generation += 1;
    this.configVersion += 1;
  }

  async confirmDownloadMissingNmtPacks(): Promise<boolean> {
    const prompt = this.missingNmtPrompt;
    if (!prompt) return false;
    this.missingNmtPrompt = null;
    this.dismissedNmtPromptSig = "";
    const packIds = prompt.packs.map((p) => p.id);
    return this.downloadNmtPacks(packIds, prompt.retryToken);
  }

  async confirmFirstUseWithLite() {
    const mode = this.pendingEnableMode ?? "translate";
    this.firstUseModalOpen = false;
    this.pendingEnableMode = null;
    await this.setEngine("gg_translate");
    this.generation += 1;
    this.configVersion += 1;
    settingsStore.update((d) => {
      d.accessibility.firstAiPromptSeen = true;
      d.accessibility.translationEngine = "gg_translate";
      d.accessibility.translationModelTier = "lite";
      if (mode === "translate") {
        d.accessibility.aiTranslationOverlay = true;
      } else {
        d.accessibility.bubbleAutoZoom = true;
      }
    });
  }

  async confirmFirstUseWithTier2() {
    if (!this.tier2Supported) {
      toasts.push(settingsStore.t.a11yTier2Unsupported, "info", 2800);
      await this.confirmFirstUseWithLite();
      return;
    }
    const mode = this.pendingEnableMode ?? "translate";
    this.firstUseModalOpen = false;
    this.pendingEnableMode = null;
    await this.setEngine("ai_local");
    if (this.tier2Ready) {
      await this.setTier("qwen3_vl_2b");
    }
    settingsStore.update((d) => {
      d.accessibility.firstAiPromptSeen = true;
      d.accessibility.translationEngine = "ai_local";
      if (mode === "translate") {
        d.accessibility.aiTranslationOverlay = true;
      } else {
        d.accessibility.bubbleAutoZoom = true;
      }
    });
    if (!this.tier2Ready) {
      void this.downloadTier2();
    }
  }

  async setTier(tier: TranslationModelTier): Promise<boolean> {
    if (tier === "qwen3_vl_2b" && (!this.tier2Ready || !this.tier2Supported)) {
      return false;
    }
    this.busyAction = "tier";
    this.lastError = null;
    this.missingNmtPrompt = null;
    try {
      const next = await api.aiSetTier(tier);
      this.status = next;
      settingsStore.update((d) => {
        d.accessibility.translationModelTier = next.activeTier;
      });
      this.generation += 1;
      this.configVersion += 1;
      this.clearRamCache();
      return true;
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      this.lastError = f.detail || f.title;
      toasts.push(this.lastError, "error", 3200);
      return false;
    } finally {
      this.busyAction = null;
    }
  }

  async downloadTier2(): Promise<boolean> {
    if (this.downloading) return false;
    if (!this.tier2Supported) {
      toasts.push(settingsStore.t.a11yTier2Unsupported, "info", 2800);
      return false;
    }
    this.busyAction = "download";
    this.downloadingNmtPackId = null;
    this.lastError = null;
    const reqBytes = this.tier2Model?.requiredBytes ?? DEFAULT_TIER2_REQUIRED_BYTES;
    const initBytes = Math.min(reqBytes, this.tier2PartialBytes);
    this.downloadProgress = {
      stage: "starting",
      assetId: "qwen3-vl-2b",
      fileIndex: 0,
      fileCount: 2,
      downloadedBytes: initBytes,
      totalBytes: reqBytes,
      percent: reqBytes > 0 ? (initBytes / reqBytes) * 100 : 0,
      speedBytesPerSec: 0,
      message: null,
    };
    try {
      const next = await api.aiDownloadTier2((ev) => {
        if (ev.stage === "paused" || ev.stage === "cancelled") {
          this.downloadProgress = null;
        } else {
          this.downloadProgress = ev;
        }
      });
      this.status = next;
      this.downloadProgress = null;
      if (next.tier2Ready) {
        settingsStore.update((d) => {
          d.accessibility.translationModelTier = next.activeTier;
        });
        this.generation += 1;
        this.configVersion += 1;
        this.clearRamCache();
        toasts.push(settingsStore.t.a11yDownloadCompleteToast, "success", 2800);
        return true;
      }
      return false;
    } catch (err) {
      this.downloadProgress = null;
      const f = formatAppError(err, settingsStore.value.language);
      const msg = f.detail || f.title;
      if (!/cancel|pause/i.test(msg)) {
        this.lastError = msg;
        toasts.push(msg, "error", 3600);
      }
      await this.refreshStatus();
      return false;
    } finally {
      this.busyAction = null;
    }
  }

  async downloadNmtPacks(packIds: string[], retryToken?: string): Promise<boolean> {
    const cleanIds = Array.from(new Set(packIds.map((id) => id.trim()).filter(Boolean)));
    if (cleanIds.length === 0 || this.downloading) return false;
    this.busyAction = "download";
    this.downloadingNmtPackId = cleanIds[0];
    this.lastError = null;
    this.dismissedNmtPromptSig = "";

    const estimatedBytes = cleanIds.reduce((sum, id) => {
      const found = this.nmtPacks.find((p) => p.id === id);
      return sum + (found?.requiredBytes ?? 0);
    }, 0);

    this.downloadProgress = {
      stage: "starting",
      assetId: cleanIds[0],
      fileIndex: 0,
      fileCount: cleanIds.length,
      downloadedBytes: 0,
      totalBytes: estimatedBytes,
      percent: 0,
      speedBytesPerSec: 0,
      message: null,
    };

    try {
      const next = await api.aiDownloadNmtPacks(cleanIds, (ev) => {
        this.downloadProgress = ev;
        if (isNmtAssetId(ev.assetId)) {
          this.downloadingNmtPackId = ev.assetId;
        }
      });
      this.status = next;
      this.downloadProgress = null;
      this.downloadingNmtPackId = null;
      this.generation += 1;
      this.clearRamCache();
      toasts.push(settingsStore.t.a11yNmtPackReadyToast, "success", 2600);
      if (retryToken && settingsStore.value.accessibility.aiTranslationOverlay) {
        void this.processPage(retryToken, { detectOnly: false });
      }
      return true;
    } catch (err) {
      this.downloadProgress = null;
      this.downloadingNmtPackId = null;
      const f = formatAppError(err, settingsStore.value.language);
      const msg = f.detail || f.title;
      if (!/cancel/i.test(msg)) {
        this.lastError = msg;
        toasts.push(msg, "error", 3600);
      }
      await this.refreshStatus();
      return false;
    } finally {
      this.busyAction = null;
    }
  }

  async deleteNmtPack(packId: string): Promise<boolean> {
    if (!packId || this.busyAction) return false;
    this.busyAction = "delete";
    this.lastError = null;
    try {
      const next = await api.aiDeleteNmtPack(packId);
      this.status = next;
      this.generation += 1;
      this.clearRamCache();
      toasts.push(settingsStore.t.a11yNmtPackDeletedToast, "info", 2400);
      return true;
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      this.lastError = f.detail || f.title;
      toasts.push(this.lastError, "error", 3200);
      return false;
    } finally {
      this.busyAction = null;
    }
  }

  async pauseDownload() {
    if (!this.downloading && this.busyAction !== "download") return;
    this.busyAction = "pause";
    try {
      const next = await api.aiPauseDownload();
      this.status = next;
      this.downloadProgress = null;
      toasts.push(settingsStore.t.a11yDownloadPausedToast, "info", 2200);
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error", 3000);
    } finally {
      this.busyAction = null;
    }
  }

  async cancelDownload() {
    if (
      !this.downloading &&
      this.busyAction !== "download" &&
      !this.downloadPaused &&
      this.tier2PartialBytes <= 0
    ) {
      return;
    }
    this.busyAction = "cancel";
    try {
      const next = await api.aiCancelDownload();
      this.status = next;
      this.downloadProgress = null;
      this.downloadingNmtPackId = null;
      toasts.push(settingsStore.t.a11yDownloadCancelledToast, "info", 2200);
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      toasts.push(f.detail || f.title, "error", 3000);
    } finally {
      this.busyAction = null;
    }
  }

  async deleteTier2(): Promise<boolean> {
    if (this.busyAction) return false;
    this.busyAction = "delete";
    this.lastError = null;
    try {
      const next = await api.aiDeleteTier2();
      this.status = next;
      settingsStore.update((d) => {
        d.accessibility.translationModelTier = next.activeTier;
      });
      this.generation += 1;
      this.configVersion += 1;
      this.clearRamCache();
      toasts.push(settingsStore.t.a11yModelDeletedToast, "info", 2400);
      return true;
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      this.lastError = f.detail || f.title;
      toasts.push(this.lastError, "error", 3200);
      return false;
    } finally {
      this.busyAction = null;
    }
  }

  async setEngine(engine: TranslationEngine): Promise<boolean> {
    this.lastError = null;
    this.translationPaused = false;
    this.missingNmtPrompt = null;
    this.pageErrors = {};
    this.pageMissingPacks = {};
    this.lastEffectiveEngine = null;
    this.lastFallbackFromAiLocal = false;
    this.generation += 1;
    this.configVersion += 1;
    try {
      // Let backend `ai_set_engine` atomically persist settings, unload Tier 2 when leaving
      // `ai_local`, and emit `settings://changed` without racing a concurrent `set_settings` IPC.
      const next = await api.aiSetEngine(engine);
      this.status = next;
      if (settingsStore.value.accessibility.translationEngine !== engine) {
        settingsStore.value = {
          ...settingsStore.value,
          accessibility: {
            ...settingsStore.value.accessibility,
            translationEngine: engine,
          },
        };
      }
      return true;
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      this.lastError = f.detail || f.title;
      return false;
    }
  }

  async loadSeriesContext(seriesId: number, autoRescanIfUnlocked = true): Promise<SeriesContextView | null> {
    this.loadingSeriesContext = true;
    try {
      const [ctx, glossary] = await Promise.all([
        api.aiGetSeriesContext(seriesId),
        api.aiListGlossary(seriesId, false),
      ]);
      this.seriesContext = ctx;
      this.glossaryEntries = glossary;

      if (
        autoRescanIfUnlocked &&
        this.activeEngine === "ai_local" &&
        (!ctx || !ctx.contextLocked) &&
        !this.autoRescannedSeries.has(seriesId)
      ) {
        this.autoRescannedSeries.add(seriesId);
        const rescanned = await api.aiRescanSeriesContext(seriesId);
        this.seriesContext = rescanned;
        return rescanned;
      }
      return ctx;
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      this.lastError = f.detail || f.title;
      return null;
    } finally {
      this.loadingSeriesContext = false;
    }
  }

  async saveSeriesContext(
    seriesId: number,
    mainContext: string,
    contextLocked = true
  ): Promise<SeriesContextView | null> {
    try {
      const saved = await api.aiSaveSeriesContext(seriesId, mainContext, contextLocked);
      this.seriesContext = saved;
      return saved;
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      this.lastError = f.detail || f.title;
      return null;
    }
  }

  async rescanSeriesContext(
    seriesId: number,
    rawDescription?: string | null
  ): Promise<SeriesContextView | null> {
    this.loadingSeriesContext = true;
    try {
      const rescanned = await api.aiRescanSeriesContext(seriesId, rawDescription);
      this.seriesContext = rescanned;
      return rescanned;
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      this.lastError = f.detail || f.title;
      return null;
    } finally {
      this.loadingSeriesContext = false;
    }
  }

  async approveNewCharacter(
    seriesId: number,
    chapId: string,
    candidate: NewCharacterCandidate
  ): Promise<GlossaryEntryView | null> {
    try {
      const entry = await api.aiUpsertGlossaryEntry({
        seriesId,
        chapId,
        charId: candidate.charId,
        rawName: candidate.rawName,
        translatedName: candidate.translatedName,
        pronouns: candidate.pronouns,
        note: candidate.note,
        approved: true,
      });
      this.glossaryEntries = [
        ...this.glossaryEntries.filter((g) => g.charId !== entry.charId),
        entry,
      ];
      this.dismissNewCharacter(candidate.charId);
      return entry;
    } catch (err) {
      const f = formatAppError(err, settingsStore.value.language);
      this.lastError = f.detail || f.title;
      return null;
    }
  }

  dismissNewCharacter(charId: string) {
    this.pendingNewCharacters = this.pendingNewCharacters.filter((c) => c.charId !== charId);
  }

  async retranslatePage(
    pageToken: string,
    opts?: {
      seriesId?: number | null;
      chapterId?: string | null;
      pageIndex?: number | null;
      layout?: ReadingLayoutMode | null;
      engineOverride?: TranslationEngine | null;
    }
  ): Promise<PageAiResultView | null> {
    return this.retranslateCurrentPage(pageToken, opts);
  }

  async retranslateCurrentPage(
    pageToken: string,
    opts?: {
      seriesId?: number | null;
      chapterId?: string | null;
      pageIndex?: number | null;
      layout?: ReadingLayoutMode | null;
      engineOverride?: TranslationEngine | null;
    }
  ): Promise<PageAiResultView | null> {
    if (!pageToken) return null;
    this.translationPaused = false;
    if (!settingsStore.value.accessibility.aiTranslationOverlay) {
      settingsStore.update((d) => {
        d.accessibility.firstAiPromptSeen = true;
        d.accessibility.aiTranslationOverlay = true;
      });
    }
    const targetEngine = opts?.engineOverride ?? this.activeEngine;
    // Invalidate Tier 3 translation only; keep Tier 2 detectOnly cache intact.
    const fullKey = this.cacheKey(pageToken, false, targetEngine);
    const nextCache = { ...this.pageCache };
    delete nextCache[fullKey];
    this.completedKeys.delete(fullKey);
    this.pageCache = nextCache;
    this.clearPageError(pageToken);
    this.clearPageMissingPacks(pageToken);
    return this.processPage(pageToken, {
      detectOnly: false,
      seriesId: opts?.seriesId,
      chapterId: opts?.chapterId,
      pageIndex: opts?.pageIndex,
      layout: opts?.layout,
      engineOverride: targetEngine,
      forceRefresh: true,
    });
  }

  async retryPage(
    pageToken: string,
    detectOnly: boolean,
    opts?: {
      seriesId?: number | null;
      chapterId?: string | null;
      pageIndex?: number | null;
      layout?: ReadingLayoutMode | null;
    }
  ): Promise<PageAiResultView | null> {
    if (!pageToken) return null;
    this.translationPaused = false;
    const fullKey = this.cacheKey(pageToken, false);
    const detectKey = this.cacheKey(pageToken, true);
    const nextCache = { ...this.pageCache };
    delete nextCache[fullKey];
    delete nextCache[detectKey];
    this.completedKeys.delete(fullKey);
    this.completedKeys.delete(detectKey);
    this.pageCache = nextCache;
    this.clearPageError(pageToken);
    this.clearPageMissingPacks(pageToken);
    this.dismissedNmtPromptSig = "";
    return this.processPage(pageToken, {
      detectOnly,
      seriesId: opts?.seriesId ?? null,
      chapterId: opts?.chapterId ?? null,
      pageIndex: opts?.pageIndex ?? null,
      layout: opts?.layout ?? null,
      engineOverride: this.activeEngine,
      forceRefresh: true,
    });
  }

  isPageDone(pageToken: string, detectOnly: boolean): boolean {
    if (!pageToken) return false;
    const fullKey = this.cacheKey(pageToken, false);
    if (this.completedKeys.has(fullKey)) return true;
    if (detectOnly) {
      return this.completedKeys.has(this.cacheKey(pageToken, true));
    }
    return false;
  }

  updateViewport(chapterId: string, pageIndex: number) {
    this.scheduler.updateViewport(chapterId, pageIndex);
  }

  schedulePage(
    pageToken: string,
    opts: {
      detectOnly: boolean;
      focusY?: number;
      seriesId?: number | null;
      chapterId: string;
      pageIndex: number;
      layout?: ReadingLayoutMode | null;
      priority?: AiJobPriority;
    }
  ): Promise<PageAiResultView | null> {
    if (!pageToken || this.translationPaused) return Promise.resolve(null);
    const cacheKey = this.cacheKey(pageToken, opts.detectOnly);
    return this.scheduler.enqueue({
      cacheKey,
      pageToken,
      pageIndex: opts.pageIndex,
      chapterId: opts.chapterId,
      priority: opts.priority,
      run: (signal) => this.processPage(pageToken, { ...opts, signal }),
    });
  }

  async processPage(
    pageToken: string,
    opts: {
      detectOnly: boolean;
      focusY?: number;
      seriesId?: number | null;
      chapterId?: string | null;
      pageIndex?: number | null;
      layout?: ReadingLayoutMode | null;
      engineOverride?: TranslationEngine | null;
      forceRefresh?: boolean;
      signal?: AbortSignal;
    }
  ): Promise<PageAiResultView | null> {
    if (!pageToken || this.translationPaused || opts.signal?.aborted) return null;
    const a11y = settingsStore.value.accessibility;
    if (!a11y.aiTranslationOverlay && !a11y.bubbleAutoZoom) {
      return null;
    }

    const effectiveDetectOnly = opts.detectOnly || !a11y.aiTranslationOverlay;
    const targetEngine = opts.engineOverride ?? this.activeEngine;
    const fullKey = this.cacheKey(pageToken, false, targetEngine);
    if (!opts.forceRefresh && this.completedKeys.has(fullKey) && this.pageCache[fullKey]) {
      return this.pageCache[fullKey];
    }

    const key = this.cacheKey(pageToken, effectiveDetectOnly, targetEngine);
    if (!opts.forceRefresh && this.completedKeys.has(key) && this.pageCache[key]) {
      return this.pageCache[key];
    }

    const existing = this.inFlightPromises.get(key);
    if (existing && !opts.forceRefresh) return existing;

    const gen = this.generation;
    const targetLang = this.effectiveTargetLang;
    const focusY = Math.max(0, Math.min(1000, Math.round(opts.focusY ?? 500)));

    this.clearPageError(pageToken);
    this.clearPageMissingPacks(pageToken);
    this.inFlightPages = { ...this.inFlightPages, [pageToken]: true };

    const notifyErrorOnce = (msg: string) => {
      const now = Date.now();
      if (msg !== this.lastErrorToastMsg || now - this.lastErrorToastAt > 4000) {
        this.lastErrorToastMsg = msg;
        this.lastErrorToastAt = now;
        toasts.push(msg, "error", 3600);
      }
    };

    const promise = (async (): Promise<PageAiResultView | null> => {
      try {
        if (this.purgePromise) {
          await this.purgePromise;
        }
        if (this.cancelJobsPromise) {
          await this.cancelJobsPromise;
        }
        const beforeInvoke = settingsStore.value.accessibility;
        if (
          opts.signal?.aborted ||
          gen !== this.generation ||
          (!beforeInvoke.aiTranslationOverlay && !beforeInvoke.bubbleAutoZoom)
        ) {
          return null;
        }
        const res = await api.aiTranslatePage(
          {
            pageToken,
            targetLang,
            detectOnly: effectiveDetectOnly,
            generation: gen,
            focusY,
            seriesId: opts.seriesId ?? null,
            chapterId: opts.chapterId ?? null,
            pageIndex: opts.pageIndex ?? null,
            layout: opts.layout ?? null,
            engineOverride: targetEngine,
            forceRefresh: Boolean(opts.forceRefresh),
          },
          (partial) => {
            const cur = settingsStore.value.accessibility;
            if (
              opts.signal?.aborted ||
              partial.cancelled ||
              partial.aborted ||
              gen !== this.generation ||
              (!cur.aiTranslationOverlay && !cur.bubbleAutoZoom)
            ) {
              return;
            }
            // Stream each translated bubble immediately onto the page as soon as it finishes.
            this.putCache(key, partial);
          }
        );
        const cur = settingsStore.value.accessibility;
        if (
          !res ||
          opts.signal?.aborted ||
          res.cancelled ||
          res.aborted ||
          gen !== this.generation ||
          (!cur.aiTranslationOverlay && !cur.bubbleAutoZoom)
        ) {
          return null;
        }

        const missing = res.missingNmtPacks ?? [];
        if (missing.length > 0 && shouldTriggerOfflineNmtPrompt(this.activeEngine, missing)) {
          const detKey = this.cacheKey(pageToken, true);
          this.putCache(detKey, { ...res, detectOnly: true });
          this.completedKeys.add(detKey);
          this.pageMissingPacks = { ...this.pageMissingPacks, [pageToken]: missing };
          return res;
        }

        if (res.engineUsed) {
          this.lastEffectiveEngine = res.engineUsed;
        }
        this.lastFallbackFromAiLocal = false;

        if (res.error) {
          this.pageErrors = { ...this.pageErrors, [pageToken]: res.error };
          this.lastError = res.error;
          notifyErrorOnce(res.error);
          if (res.regions.length > 0) {
            this.putCache(key, res);
          }
          return res;
        }

        this.putCache(key, res);
        // Mark clean completions (including silent 0-bubble pages) done so scrolling does not
        // repeatedly re-run AI detection on art-only pages.
        this.completedKeys.add(key);
        if (
          targetEngine === "ai_local" &&
          settingsStore.value.accessibility.newCharacterPromptEnabled &&
          res.newCharacters &&
          res.newCharacters.length > 0
        ) {
          const existingIds = new Set(this.pendingNewCharacters.map((c) => c.charId));
          const fresh = res.newCharacters.filter((c) => !existingIds.has(c.charId));
          if (fresh.length > 0) {
            this.pendingNewCharacters = [...this.pendingNewCharacters, ...fresh];
          }
        }
        return res;
      } catch (err) {
        if (gen === this.generation) {
          const f = formatAppError(err, settingsStore.value.language);
          const msg = f.detail || f.title;
          this.pageErrors = { ...this.pageErrors, [pageToken]: msg };
          this.lastError = msg;
          notifyErrorOnce(msg);
        }
        return null;
      } finally {
        this.inFlightPromises.delete(key);
        if (this.inFlightPages[pageToken]) {
          const nextMap = { ...this.inFlightPages };
          delete nextMap[pageToken];
          this.inFlightPages = nextMap;
        }
      }
    })();

    this.inFlightPromises.set(key, promise);
    return promise;
  }

  cancelJobs() {
    this.generation += 1;
    this.inFlightPages = {};
    this.inFlightPromises.clear();
    this.scheduler.cancelAll();
  }

  async disableAndPurge() {
    if (this.purgePromise) {
      await this.purgePromise;
      return;
    }
    this.peekOriginal = false;
    this.missingNmtPrompt = null;
    this.generation += 1;
    this.clearRamCache();
    const run = (async () => {
      try {
        const next = await api.aiHardUnloadAndPurge();
        if (next) {
          this.status = next;
        }
      } catch {
        // Ignore outside Tauri runtime.
      }
    })();
    this.purgePromise = run;
    try {
      await run;
    } finally {
      if (this.purgePromise === run) {
        this.purgePromise = null;
      }
    }
  }
}

export const aiTranslateStore = new AiTranslateStore();
