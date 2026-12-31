import { batterySaverTargetFps, setJsFrameRateCap } from "./batterySaverCore";
import { setReducedMotion } from "./motion";
import type { BatterySaverMode, OneHandedMode, Settings, Theme } from "./types";

const BOOT_APPEARANCE_KEY = "rtmaga.boot.appearance.v1";

interface BootAppearanceCache {
  themeMode: Theme;
  reduceMotion: boolean;
  oneHandedMode: OneHandedMode;
  batterySaver: BatterySaverMode;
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
    const batterySaver: BatterySaverMode =
      parsed.batterySaver === "fps30" || parsed.batterySaver === "fps60"
        ? parsed.batterySaver
        : "off";
    return {
      themeMode,
      reduceMotion: Boolean(parsed.reduceMotion),
      oneHandedMode,
      batterySaver,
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
  setJsFrameRateCap(batterySaverTargetFps(cached?.batterySaver ?? "off"));
}

export function saveBootAppearance(settings: Settings): void {
  if (typeof window === "undefined") return;
  try {
    const payload: BootAppearanceCache = {
      themeMode: settings.theme,
      reduceMotion: Boolean(settings.accessibility?.reduceMotion),
      oneHandedMode: settings.accessibility?.oneHandedMode ?? "default",
      batterySaver: settings.accessibility?.batterySaver ?? "off",
    };
    window.localStorage?.setItem(BOOT_APPEARANCE_KEY, JSON.stringify(payload));
  } catch {
  }
}
