import { api } from "../api";
import {
  DEFAULT_CUSTOM_BACKGROUND,
  normalizeCustomBackground,
} from "../backgroundMedia";
import { saveBootAppearance } from "../bootAppearance";
import { getDict, getLocale } from "../i18n";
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
  private saveTimer: number | null = null;
  private saveVersion = 0;
  private inFlightSaves = 0;
  private pendingExternalSettings: Settings | null = null;
  private lastAppearanceKey = "";

  private applyAppearance(settings: Settings) {
    const resolved = resolveTheme(settings.theme);
    const oneHanded = settings.accessibility?.oneHandedMode ?? "default";
    const reduceMotion = settings.accessibility?.reduceMotion ?? false;
    setReducedMotion(reduceMotion);
    saveBootAppearance(settings);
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

  async init() {
    if (this.initialized) return;
    this.initialized = true;

    this.applyAppearance(this.value);
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", () => {
      if (this.value.theme === "system") {
        this.applyAppearance(this.value);
      }
    });

    try {
      const s = await api.getSettings();
      this.value = mergeSettings(s);
      this.applyAppearance(this.value);
    } catch {
    } finally {
      this.loaded = true;
    }

    try {
      await api.onSettingsChanged((s) => {
        if (this.saveTimer !== null || this.inFlightSaves > 0) {
          this.pendingExternalSettings = s;
          return;
        }
        this.value = mergeSettings(s);
        this.applyAppearance(this.value);
      });
    } catch {
    }
  }

  applyExternal(saved: Settings) {
    this.value = mergeSettings(saved);
    this.applyAppearance(this.value);
  }

  update(mutator: (draft: Settings) => void, debounceMs = 0) {
    const draft = $state.snapshot(this.value) as Settings;
    mutator(draft);
    draft.ui = {
      navOrder: normalizeNavOrder(draft.ui?.navOrder),
      background: normalizeCustomBackground(draft.ui?.background),
    };
    this.value = draft;
    this.applyAppearance(draft);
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

  private schedulePersist(payload: Settings, debounceMs: number) {
    if (this.saveTimer !== null) {
      window.clearTimeout(this.saveTimer);
      this.saveTimer = null;
    }

    const version = ++this.saveVersion;
    const run = async () => {
      this.saveTimer = null;
      this.inFlightSaves += 1;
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
    };

    if (debounceMs > 0) {
      this.saveTimer = window.setTimeout(run, debounceMs);
    } else {
      void run();
    }
  }
}

export const settingsStore = new SettingsStore();
