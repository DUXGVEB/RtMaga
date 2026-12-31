import { api } from "../api";
import {
  DEFAULT_CUSTOM_BACKGROUND,
  normalizeCustomBackground,
} from "../backgroundMedia";
import { saveBootAppearance } from "../bootAppearance";
import { getDict, getLocale } from "../i18n";
import { setJsFrameRateCap } from "../batterySaver";
import { setReducedMotion } from "../motion";
import { DEFAULT_NAV_ORDER, normalizeNavOrder } from "../themeAccent";
import type { FloatingScreenKey, ReaderSettings, Settings, SettingsSection, Theme } from "../types";
import { toasts } from "./toast.svelte";

const ALL_FLOATING_SCREENS: FloatingScreenKey[] = [
  "home",
  "sources",
  "browse",
  "bookmarks",
  "history",
  "manga",
  "reader",
  "settings",
];

export const DEFAULT_SETTINGS: Settings = {
  language: "en",
  theme: "system",
  ui: {
    navOrder: [...DEFAULT_NAV_ORDER],
    background: { ...DEFAULT_CUSTOM_BACKGROUND },
  },
  device: {
    customName: null,
  },
  reader: {
    width: { mode: "px", value: 800 },
    gapPx: 8,
    preloadImages: 6,
    autoNextChapter: true,
    autoWebtoonDetect: true,
    orientationLock: "portrait",
    readerBg: "dark",
    vertical: {
      pageGapPx: 8,
      dimUnfocused: false,
      dimLevel: 50,
      noGapMode: false,
    },
    behavior: {
      keepScreenOn: true,
      skipBrokenImages: false,
      autoMarkReadOnOpen: false,
      doubleTapAction: "zoom",
      verticalMarginPx: 0,
      navigationSpeed: 5,
    },
  },
  floating: {
    scrollToTopScreens: [...ALL_FLOATING_SCREENS],
    scrollToTop: {
      edge: "right",
      verticalPercent: 82,
    },
    showReaderSettings: true,
    readerSettings: {
      edge: "right",
      verticalPercent: 68,
    },
    showOrientationLock: true,
    orientationLock: {
      edge: "right",
      verticalPercent: 54,
    },
    autoDimInReader: true,
  },
  accessibility: {
    oneHandedMode: "default",
    reduceMotion: false,
    batterySaver: "off",
    autoBatterySaver: true,
  },
  readingNotification: {
    enabled: true,
    privacyMode: "auto",
  },
  updates: {
    enabled: true,
    intervalHours: 6,
    notifyWindows: true,
    checkAppUpdates: true,
    backgroundNetwork: "any",
    completedPolicy: "skip",
    lastPromptedAppVersion: null,
  },
  sources: {
    headlessEnabled: true,
    maxConnPerHost: 4,
    speedLimitKbps: 0,
  },
  doh: {
    enabled: false,
    providerId: "cloudflare",
    profileId: "default",
    customProfileId: null,
    allowSystemFallback: true,
  },
  proxy: {
    enabled: false,
    defaultProxy: {
      protocol: "socks5",
      host: "",
      port: 1080,
      username: null,
      password: null,
    },
    allowDirectFallback: false,
    domainRules: [],
  },
  cache: {
    maxMb: 128,
  },
  urlDiscovery: {
    customSearchEndpoint: null,
    customSearchApiKey: null,
    defaultNonCanvasOnly: false,
  },
  aiTranslation: {
    engine: "google_translate",
    sourceLang: "auto",
    targetLang: "",
    readingDirection: "auto",
    translationStyle: "natural",
    honorificsMode: "keep",
    useChapterContext: true,
    sfxMode: "skip",
    overlayMode: "replace",
    fontScalePercent: 100,
    maskOpacityPercent: 100,
    triggerMode: "manual_page",
    autoFallbackToGoogle: true,
    modelDownloadNetwork: "wifi_only",
    localNmtModel: "mlkit_fast",
    localSlmEndpoint: null,
    localSlmModelPath: null,
    geminiModel: "gemini-2.5-flash-lite",
    geminiApiKey: null,
    groqModel: "llama-3.1-8b-instant",
    groqApiKey: null,
    openrouterModel: "google/gemini-2.5-flash-lite",
    openrouterApiKey: null,
    debugApiBaseOverride: null,
  },
};

function pickReadingNotification(
  raw: Partial<Settings["readingNotification"]> | undefined,
): Partial<Settings["readingNotification"]> {
  const out: Partial<Settings["readingNotification"]> = {};
  if (typeof raw?.enabled === "boolean") out.enabled = raw.enabled;
  if (raw?.privacyMode) out.privacyMode = raw.privacyMode;
  return out;
}

export function normalizeReaderSettings(
  rawReader?: Partial<ReaderSettings> | null,
  fallback: ReaderSettings = DEFAULT_SETTINGS.reader,
): ReaderSettings {
  const src = rawReader ?? {};
  const mergedVertical = {
    ...fallback.vertical,
    ...(src.vertical ?? {}),
  };
  if (
    src.vertical?.pageGapPx === undefined &&
    typeof src.gapPx === "number" &&
    src.gapPx > 0
  ) {
    mergedVertical.pageGapPx = src.gapPx;
  }
  const preloadRaw = src.preloadImages ?? fallback.preloadImages;
  const clampedPreload = Math.max(5, Math.min(8, Number(preloadRaw) || fallback.preloadImages));

  return {
    ...fallback,
    ...src,
    preloadImages: clampedPreload,
    vertical: mergedVertical,
    behavior: {
      ...fallback.behavior,
      ...(src.behavior ?? {}),
    },
  };
}

function mergeSettings(raw: Partial<Settings>): Settings {
  const rawUi = raw.ui ?? ({} as Partial<Settings["ui"]>);
  const rawFloating = raw.floating ?? ({} as Partial<Settings["floating"]>);
  const rawProxy = raw.proxy ?? ({} as Partial<Settings["proxy"]>);
  const rawDoh = raw.doh ?? ({} as Partial<Settings["doh"]>);

  return {
    language: raw.language ?? DEFAULT_SETTINGS.language,
    theme: raw.theme ?? DEFAULT_SETTINGS.theme,
    ui: {
      navOrder: normalizeNavOrder(rawUi.navOrder),
      background: normalizeCustomBackground(rawUi.background),
    },
    device: {
      ...DEFAULT_SETTINGS.device,
      ...(raw.device ?? {}),
    },
    reader: normalizeReaderSettings(raw.reader, DEFAULT_SETTINGS.reader),
    floating: {
      ...DEFAULT_SETTINGS.floating,
      ...rawFloating,
      scrollToTopScreens: Array.isArray(rawFloating.scrollToTopScreens)
        ? rawFloating.scrollToTopScreens
        : [...ALL_FLOATING_SCREENS],
      scrollToTop: {
        ...DEFAULT_SETTINGS.floating.scrollToTop,
        ...(rawFloating.scrollToTop ?? {}),
      },
      readerSettings: {
        ...DEFAULT_SETTINGS.floating.readerSettings,
        ...(rawFloating.readerSettings ?? {}),
      },
      orientationLock: {
        ...DEFAULT_SETTINGS.floating.orientationLock,
        ...(rawFloating.orientationLock ?? {}),
      },
    },
    accessibility: {
      ...DEFAULT_SETTINGS.accessibility,
      ...(raw.accessibility ?? {}),
    },
    readingNotification: {
      ...DEFAULT_SETTINGS.readingNotification,
      ...pickReadingNotification(raw.readingNotification),
    },
    updates: { ...DEFAULT_SETTINGS.updates, ...(raw.updates ?? {}) },
    sources: { ...DEFAULT_SETTINGS.sources, ...(raw.sources ?? {}) },
    doh: { ...DEFAULT_SETTINGS.doh, ...rawDoh },
    proxy: {
      ...DEFAULT_SETTINGS.proxy,
      ...rawProxy,
      defaultProxy: {
        ...DEFAULT_SETTINGS.proxy.defaultProxy,
        ...(rawProxy.defaultProxy ?? {}),
      },
      domainRules: Array.isArray(rawProxy.domainRules) ? rawProxy.domainRules : [],
    },
    cache: { ...DEFAULT_SETTINGS.cache, ...(raw.cache ?? {}) },
    urlDiscovery: {
      ...DEFAULT_SETTINGS.urlDiscovery,
      ...(raw.urlDiscovery ?? {}),
    },
    aiTranslation: {
      ...DEFAULT_SETTINGS.aiTranslation,
      ...(raw.aiTranslation ?? {}),
      openrouterModel:
        raw.aiTranslation?.openrouterModel === "qwen/qwen-2.5-7b-instruct"
          ? "qwen/qwen3-32b"
          : (raw.aiTranslation?.openrouterModel ?? DEFAULT_SETTINGS.aiTranslation.openrouterModel),
    },
  };
}

function resolveTheme(theme: Theme): "light" | "dark" {
  const prefersDark =
    typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches;
  return theme === "system" ? (prefersDark ? "dark" : "light") : theme;
}

class SettingsStore {
  value = $state<Settings>(structuredClone(DEFAULT_SETTINGS));
  resolvedTheme = $state<"light" | "dark">("light");
  loaded = $state(false);

  t = $derived(getDict(this.value.language));
  locale = $derived(getLocale(this.value.language));

  private initialized = false;
  private hydratedFromBackend = false;
  private hydrationPromise: Promise<boolean> | null = null;
  private pendingMutators: Array<(draft: Settings) => void> = [];
  private saveTimer: number | null = null;
  private saveVersion = 0;
  private inFlightSaves = 0;
  private saveChain: Promise<void> = Promise.resolve();
  private pendingPersistPayload: Settings | null = null;
  private pendingExternalSettings: Settings | null = null;
  private lastAppearanceKey = "";

  private applyAppearance(settings: Settings, persistBootCache = true) {
    const resolved = resolveTheme(settings.theme);
    const oneHanded = settings.accessibility?.oneHandedMode ?? "default";
    const reduceMotion = settings.accessibility?.reduceMotion ?? false;
    const batterySaver = settings.accessibility?.batterySaver ?? "off";
    setReducedMotion(reduceMotion);
    setJsFrameRateCap(batterySaver === "fps30" ? 30 : batterySaver === "fps60" ? 60 : 0);
    if (persistBootCache) {
      saveBootAppearance(settings);
    }
    const key = `${resolved}|${settings.language}|${oneHanded}|${reduceMotion ? 1 : 0}`;
    this.resolvedTheme = resolved;
    if (key === this.lastAppearanceKey) return;
    this.lastAppearanceKey = key;

    const root = document.documentElement;
    delete root.dataset.themeTransition;
    root.setAttribute("data-theme", resolved);
    root.setAttribute("lang", settings.language);
    root.setAttribute("data-one-handed", oneHanded);
    root.style.removeProperty("--accent");
    root.style.removeProperty("--accent-hover");
    root.style.removeProperty("--accent-soft");
    root.style.removeProperty("--accent-fg");
  }

  private async loadInitialSettingsWithRetry(): Promise<boolean> {
    if (this.hydratedFromBackend) return true;
    if (this.hydrationPromise) return this.hydrationPromise;

    const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    const retryDelaysMs = isTauri
      ? [0, 100, 150, 200, 250, 300, 400, 500, 500, 500, 500, 500, 500, 500, 500, 500, 500, 500, 500, 500]
      : [0];

    const run = async (): Promise<boolean> => {
      for (const delayMs of retryDelaysMs) {
        if (this.hydratedFromBackend) return true;
        if (delayMs > 0) {
          await new Promise<void>((resolve) => {
            window.setTimeout(resolve, delayMs);
          });
          if (this.hydratedFromBackend) return true;
        }
        try {
          const s = await api.getSettings();
          const merged = mergeSettings(s);
          this.hydratedFromBackend = true;
          if (this.pendingMutators.length > 0) {
            const mutators = this.pendingMutators.splice(0, this.pendingMutators.length);
            for (const mutator of mutators) {
              mutator(merged);
            }
            merged.ui = {
              navOrder: normalizeNavOrder(merged.ui?.navOrder),
              background: normalizeCustomBackground(merged.ui?.background),
            };
            this.value = merged;
            this.applyAppearance(merged, true);
            this.schedulePersist(merged, 0);
          } else {
            this.value = merged;
            this.applyAppearance(merged, true);
          }
          return true;
        } catch {
        }
      }
      return this.hydratedFromBackend;
    };

    const promise = run().finally(() => {
      if (this.hydrationPromise === promise) {
        this.hydrationPromise = null;
      }
    });
    this.hydrationPromise = promise;
    return promise;
  }

  async init() {
    if (this.initialized) return;
    this.initialized = true;

    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", () => {
      if (this.value.theme === "system") {
        this.applyAppearance(this.value, this.hydratedFromBackend);
      }
    });

    try {
      await api.onSettingsChanged((s) => {
        if (this.saveTimer !== null || this.inFlightSaves > 0) {
          this.pendingExternalSettings = s;
          return;
        }
        const merged = mergeSettings(s);
        this.hydratedFromBackend = true;
        if (this.pendingMutators.length > 0) {
          const mutators = this.pendingMutators.splice(0, this.pendingMutators.length);
          for (const mutator of mutators) {
            mutator(merged);
          }
          merged.ui = {
            navOrder: normalizeNavOrder(merged.ui?.navOrder),
            background: normalizeCustomBackground(merged.ui?.background),
          };
          this.value = merged;
          this.applyAppearance(merged, true);
          this.schedulePersist(merged, 0);
          return;
        }
        this.value = merged;
        this.applyAppearance(merged, true);
      });
    } catch {
    }

    try {
      const hydrated = await this.loadInitialSettingsWithRetry();
      if (!hydrated) {
        this.applyAppearance(this.value, false);
      }
    } finally {
      this.loaded = true;
    }
  }

  applyExternal(saved: Settings) {
    this.hydratedFromBackend = true;
    this.value = mergeSettings(saved);
    this.applyAppearance(this.value, true);
  }

  update(mutator: (draft: Settings) => void, debounceMs = 0) {
    const draft = $state.snapshot(this.value) as Settings;
    mutator(draft);
    draft.ui = {
      navOrder: normalizeNavOrder(draft.ui?.navOrder),
      background: normalizeCustomBackground(draft.ui?.background),
    };
    this.value = draft;

    const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (isTauri && !this.hydratedFromBackend) {
      this.applyAppearance(draft, false);
      this.pendingMutators.push(mutator);
      void this.loadInitialSettingsWithRetry();
      return;
    }

    this.applyAppearance(draft, true);
    this.schedulePersist(draft, debounceMs);
  }

  async resetSection(section: SettingsSection) {
    if (this.saveTimer !== null) {
      window.clearTimeout(this.saveTimer);
      this.saveTimer = null;
    }
    const version = ++this.saveVersion;
    try {
      const saved = await api.resetSettingsSection(section);
      if (version === this.saveVersion && this.saveTimer === null) {
        this.value = mergeSettings(saved);
        this.applyAppearance(this.value);
      }
      toasts.push(this.t.toastSectionReset, "success", 2000);
    } catch {
      toasts.push(this.t.toastSettingsSaveFailed, "error");
    }
  }

  async resetAll() {
    if (this.saveTimer !== null) {
      window.clearTimeout(this.saveTimer);
      this.saveTimer = null;
    }
    const version = ++this.saveVersion;
    try {
      const saved = await api.resetAllSettings();
      if (version === this.saveVersion && this.saveTimer === null) {
        this.value = mergeSettings(saved);
        this.applyAppearance(this.value);
      }
      toasts.push(this.t.toastAllSettingsReset, "success", 2400);
    } catch {
      toasts.push(this.t.toastSettingsSaveFailed, "error");
    }
  }

  async flush(): Promise<void> {
    if (this.saveTimer !== null) {
      window.clearTimeout(this.saveTimer);
      this.saveTimer = null;
      const payload = this.pendingPersistPayload ?? ($state.snapshot(this.value) as Settings);
      this.pendingPersistPayload = null;
      this.enqueuePersist(payload, this.saveVersion);
    }
    await this.saveChain;
  }

  private enqueuePersist(payload: Settings, version: number) {
    this.inFlightSaves += 1;
    const task = this.saveChain.then(async () => {
      try {
        const saved = await api.setSettings(payload);
        if (version === this.saveVersion && this.saveTimer === null) {
          this.value = mergeSettings(saved);
          this.applyAppearance(this.value);
        }
      } catch (err) {
        if ("__TAURI_INTERNALS__" in window) {
          console.error("Failed to save settings:", err);
          toasts.push(this.t.toastSettingsSaveFailed, "error");
        }
      } finally {
        this.inFlightSaves = Math.max(0, this.inFlightSaves - 1);
        if (this.inFlightSaves === 0 && this.saveTimer === null && this.pendingExternalSettings) {
          const ext = this.pendingExternalSettings;
          this.pendingExternalSettings = null;
          if (version === this.saveVersion) {
            this.value = mergeSettings(ext);
            this.applyAppearance(this.value);
          }
        }
      }
    });
    this.saveChain = task.catch(() => {});
  }

  private schedulePersist(payload: Settings, debounceMs: number) {
    if (this.saveTimer !== null) {
      window.clearTimeout(this.saveTimer);
      this.saveTimer = null;
    }

    const version = ++this.saveVersion;
    if (debounceMs > 0) {
      this.pendingPersistPayload = payload;
      this.saveTimer = window.setTimeout(() => {
        this.saveTimer = null;
        const latest = this.pendingPersistPayload ?? payload;
        this.pendingPersistPayload = null;
        this.enqueuePersist(latest, version);
      }, debounceMs);
    } else {
      this.pendingPersistPayload = null;
      this.enqueuePersist(payload, version);
    }
  }
}

export const settingsStore = new SettingsStore();
