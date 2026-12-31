import {
  batterySaverTargetFps,
  computeBatterySaverActivationTransition,
  getJsFrameRateCap,
  installAppFrameRatePacer,
  isAiEngineBlockedByBatterySaver,
  isBatterySaverActive,
  isLocalNmtPackBlockedByBatterySaver,
  setJsFrameRateCap,
  shouldShowBackgroundPermissionPrompt,
  type BatterySaverAiTransition,
} from "./batterySaverCore";
import { aiTranslateStore } from "./stores/aiTranslate.svelte";
import { settingsStore } from "./stores/settings.svelte";
import type { BatterySaverMode } from "./types";

export {
  batterySaverTargetFps,
  computeBatterySaverActivationTransition,
  getJsFrameRateCap,
  installAppFrameRatePacer,
  isAiEngineBlockedByBatterySaver,
  isBatterySaverActive,
  isLocalNmtPackBlockedByBatterySaver,
  setJsFrameRateCap,
  shouldShowBackgroundPermissionPrompt,
  type BatterySaverAiTransition,
};

const LAST_FPS_STORAGE_KEY = "rtmaga:lastBatterySaverFps";

let activatedByAndroidAuto = false;

export function getPreferredBatterySaverFpsMode(): "fps60" | "fps30" {
  try {
    const saved =
      typeof localStorage !== "undefined" ? localStorage.getItem(LAST_FPS_STORAGE_KEY) : null;
    if (saved === "fps30") return "fps30";
  } catch {
  }
  return "fps60";
}

function rememberBatterySaverFpsMode(mode: "fps60" | "fps30") {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(LAST_FPS_STORAGE_KEY, mode);
    }
  } catch {
  }
}

export function applyBatterySaverMode(
  nextMode: BatterySaverMode,
  source: "manual" | "android" = "manual"
) {
  const currentMode = settingsStore.value.accessibility.batterySaver ?? "off";
  const wasActive = isBatterySaverActive(currentMode);
  const willBeActive = isBatterySaverActive(nextMode);

  if (nextMode === "fps60" || nextMode === "fps30") {
    rememberBatterySaverFpsMode(nextMode);
  }
  if (source === "manual") {
    activatedByAndroidAuto = false;
  } else if (willBeActive && !wasActive) {
    activatedByAndroidAuto = true;
  } else if (!willBeActive) {
    activatedByAndroidAuto = false;
  }

  const fps = batterySaverTargetFps(nextMode);
  setJsFrameRateCap(fps);

  if (willBeActive) {
    const transition = computeBatterySaverActivationTransition(
      settingsStore.value.aiTranslation,
      aiTranslateStore.enabled
    );
    if (transition.shouldForceDisableTranslate) {
      aiTranslateStore.setEnabled(false);
    }
    settingsStore.update((d) => {
      d.accessibility.batterySaver = nextMode;
      d.aiTranslation.engine = transition.nextEngine;
      d.aiTranslation.localNmtModel = transition.nextLocalNmtModel;
    });
  } else {
    settingsStore.update((d) => {
      d.accessibility.batterySaver = "off";
    });
  }

  void settingsStore.flush().catch(() => {});
}

export function syncAndroidPowerSaveModeOnAppEnter(powerSaveActive: boolean) {
  if (!settingsStore.value.accessibility.autoBatterySaver) return;
  const currentMode = settingsStore.value.accessibility.batterySaver ?? "off";
  if (powerSaveActive) {
    if (!isBatterySaverActive(currentMode)) {
      applyBatterySaverMode(getPreferredBatterySaverFpsMode(), "android");
    }
  } else if (activatedByAndroidAuto && isBatterySaverActive(currentMode)) {
    applyBatterySaverMode("off", "android");
  }
}
