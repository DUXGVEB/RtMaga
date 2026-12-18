import { setReducedMotion } from "./motion";
import {
  DEFAULT_DARK_ACCENT,
  DEFAULT_LIGHT_ACCENT,
  normalizeHexColor,
} from "./themeAccent";
import type { OneHandedMode, Settings, Theme } from "./types";

const BOOT_APPEARANCE_KEY = "rtmaga.boot.appearance.v1";

interface BootAppearanceCache {
  themeMode: Theme;
  lightAccent: string;
  darkAccent: string;
  reduceMotion: boolean;
  oneHandedMode: OneHandedMode;
}

function resolveSystemTheme(mode: Theme): "light" | "dark" {
  if (mode === "light" || mode === "dark") return mode;
  const prefersDark =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: dark)").matches;
  return prefersDark ? "dark" : "light";
}

function readBootCache(): BootAppearanceCache | null {
  if (typeof window === "undefined") return null;
  try {
    const raw = window.localStorage?.getItem(BOOT_APPEARANCE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<BootAppearanceCache>;
    const themeMode: Theme =
      parsed.themeMode === "light" || parsed.themeMode === "dark" || parsed.themeMode === "system"
        ? parsed.themeMode
        : "system";
    const oneHandedMode: OneHandedMode =
      parsed.oneHandedMode === "left" || parsed.oneHandedMode === "right"
        ? parsed.oneHandedMode
        : "default";
    return {
      themeMode,
      lightAccent: normalizeHexColor(parsed.lightAccent, DEFAULT_LIGHT_ACCENT),
      darkAccent: normalizeHexColor(parsed.darkAccent, DEFAULT_DARK_ACCENT),
      reduceMotion: Boolean(parsed.reduceMotion),
      oneHandedMode,
    };
  } catch {
    return null;
  }
}

export function hydrateBootAppearance(): void {
  if (typeof document === "undefined") return;
  const cached = readBootCache();
  const themeMode: Theme = cached?.themeMode ?? "system";
  const resolved = resolveSystemTheme(themeMode);
  const root = document.documentElement;
  root.setAttribute("data-theme", resolved);
  root.setAttribute("data-one-handed", cached?.oneHandedMode ?? "default");
  root.style.removeProperty("--accent");
  root.style.removeProperty("--accent-hover");
  root.style.removeProperty("--accent-soft");
  root.style.removeProperty("--accent-fg");
  setReducedMotion(cached?.reduceMotion ?? false);
}

export function saveBootAppearance(settings: Settings): void {
  if (typeof window === "undefined") return;
  try {
    const payload: BootAppearanceCache = {
      themeMode: settings.theme,
      lightAccent: normalizeHexColor(settings.ui?.lightAccent, DEFAULT_LIGHT_ACCENT),
      darkAccent: normalizeHexColor(settings.ui?.darkAccent, DEFAULT_DARK_ACCENT),
      reduceMotion: Boolean(settings.accessibility?.reduceMotion),
      oneHandedMode: settings.accessibility?.oneHandedMode ?? "default",
    };
    window.localStorage?.setItem(BOOT_APPEARANCE_KEY, JSON.stringify(payload));
  } catch {
  }
}
