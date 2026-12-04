import { setReducedMotion } from "./motion";
import {
  computeAccentTokens,
  DEFAULT_DARK_ACCENT,
  DEFAULT_LIGHT_ACCENT,
  normalizeHexColor,
} from "./themeAccent";
import type { Settings, Theme } from "./types";

const BOOT_APPEARANCE_KEY = "rtmaga.boot.appearance.v1";

interface BootAppearanceCache {
  themeMode: Theme;
  lightAccent: string;
  darkAccent: string;
  reduceMotion: boolean;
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
    return {
      themeMode,
      lightAccent: normalizeHexColor(parsed.lightAccent, DEFAULT_LIGHT_ACCENT),
      darkAccent: normalizeHexColor(parsed.darkAccent, DEFAULT_DARK_ACCENT),
      reduceMotion: Boolean(parsed.reduceMotion),
    };
  } catch {
    return null;
  }
}

/**
 * Synchronously hydrates theme, accent CSS custom properties, and in-app reduced-motion
 * before Svelte mounts frame 0, eliminating first-frame backdrop/logo flicker.
 */
export function hydrateBootAppearance(): void {
  if (typeof document === "undefined") return;
  const cached = readBootCache();
  const themeMode: Theme = cached?.themeMode ?? "system";
  const resolved = resolveSystemTheme(themeMode);
  const accentHex =
    resolved === "dark"
      ? (cached?.darkAccent ?? DEFAULT_DARK_ACCENT)
      : (cached?.lightAccent ?? DEFAULT_LIGHT_ACCENT);
  const tokens = computeAccentTokens(accentHex, resolved);

  const root = document.documentElement;
  root.setAttribute("data-theme", resolved);
  root.style.setProperty("--accent", tokens.accent);
  root.style.setProperty("--accent-hover", tokens.accentHover);
  root.style.setProperty("--accent-soft", tokens.accentSoft);
  root.style.setProperty("--accent-fg", tokens.accentFg);
  setReducedMotion(cached?.reduceMotion ?? false);
}

/**
 * Persists lightweight appearance hints for next cold launch.
 */
export function saveBootAppearance(settings: Settings): void {
  if (typeof window === "undefined") return;
  try {
    const payload: BootAppearanceCache = {
      themeMode: settings.theme,
      lightAccent: normalizeHexColor(settings.ui?.lightAccent, DEFAULT_LIGHT_ACCENT),
      darkAccent: normalizeHexColor(settings.ui?.darkAccent, DEFAULT_DARK_ACCENT),
      reduceMotion: Boolean(settings.accessibility?.reduceMotion),
    };
    window.localStorage?.setItem(BOOT_APPEARANCE_KEY, JSON.stringify(payload));
  } catch {
    // Ignore storage failures in restricted WebViews.
  }
}
