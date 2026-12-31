import { normalizeLocalNmtPackId } from "./aiTranslateHelpers.ts";
import type {
  AiTranslationSettings,
  BackgroundPermissionsStatus,
  BatterySaverMode,
  LocalNmtPackId,
  TranslationEngineKind,
} from "./types.ts";

export function isBatterySaverActive(mode: BatterySaverMode | undefined | null): boolean {
  return mode === "fps60" || mode === "fps30";
}

export function batterySaverTargetFps(mode: BatterySaverMode | undefined | null): 0 | 30 | 60 {
  if (mode === "fps30") return 30;
  if (mode === "fps60") return 60;
  return 0;
}

export function isAiEngineBlockedByBatterySaver(engine: TranslationEngineKind): boolean {
  return engine !== "local_nmt";
}

export function isLocalNmtPackBlockedByBatterySaver(packId: LocalNmtPackId | string): boolean {
  return normalizeLocalNmtPackId(packId) !== "mlkit_fast";
}

export interface BatterySaverAiTransition {
  shouldForceDisableTranslate: boolean;
  nextEngine: TranslationEngineKind;
  nextLocalNmtModel: LocalNmtPackId;
}

export function computeBatterySaverActivationTransition(
  aiCfg: Pick<AiTranslationSettings, "engine" | "localNmtModel">,
  translateCurrentlyEnabled: boolean
): BatterySaverAiTransition {
  const usingLargerOrOtherModel =
    isAiEngineBlockedByBatterySaver(aiCfg.engine) ||
    isLocalNmtPackBlockedByBatterySaver(aiCfg.localNmtModel);
  return {
    shouldForceDisableTranslate: translateCurrentlyEnabled && usingLargerOrOtherModel,
    nextEngine: "local_nmt",
    nextLocalNmtModel: "mlkit_fast",
  };
}

export function shouldShowBackgroundPermissionPrompt(
  currentAppVersion: string,
  lastPromptedAppVersion: string | null | undefined,
  perms: Pick<BackgroundPermissionsStatus, "notificationsGranted" | "ignoringBatteryOptimizations">
): boolean {
  const cleanVersion = currentAppVersion.trim();
  if (!cleanVersion) return false;
  if ((lastPromptedAppVersion ?? "").trim() === cleanVersion) return false;
  return !perms.notificationsGranted || !perms.ignoringBatteryOptimizations;
}

interface TrackedWaapiAnim {
  anim: Animation;
  lastTickTs: number | null;
  currentMs: number;
  totalDurationMs: number;
  origPlay: (() => void) | null;
}

let jsTargetFps: 0 | 30 | 60 = 0;
let nativeRaf: ((cb: FrameRequestCallback) => number) | null = null;
let nativeCancelRaf: ((handle: number) => void) | null = null;
let nativeElementAnimate: typeof Element.prototype.animate | null = null;
let pacerInstalled = false;
let nextWrappedId = 1;
let driverNativeId: number | null = null;
let lastBatchTickTs: number | null = null;
const pendingRafCallbacks = new Map<number, FrameRequestCallback>();
const trackedAnimations = new Set<TrackedWaapiAnim>();
let kickDriver: (() => void) | null = null;

function applyFpsDataset(fps: 0 | 30 | 60) {
  if (typeof document !== "undefined" && document.documentElement) {
    document.documentElement.dataset.fpsCap = String(fps);
  }
}

function restoreAnimPlay(item: TrackedWaapiAnim) {
  if (!item.origPlay) return;
  try {
    delete (item.anim as unknown as { play?: unknown }).play;
  } catch {
  }
  item.origPlay = null;
}

function resumeTrackedAnimationsNative() {
  if (trackedAnimations.size === 0) return;
  const list = Array.from(trackedAnimations);
  trackedAnimations.clear();
  for (const item of list) {
    restoreAnimPlay(item);
    try {
      if (item.anim.playState === "paused") {
        item.anim.play();
      }
    } catch {
    }
  }
}

function isCssBackedAnimation(anim: Animation): boolean {
  if (typeof CSSAnimation !== "undefined" && anim instanceof CSSAnimation) return true;
  if (typeof CSSTransition !== "undefined" && anim instanceof CSSTransition) return true;
  return false;
}

function captureWaapiAnimation(anim: Animation) {
  for (const existing of trackedAnimations) {
    if (existing.anim === anim) return;
  }
  const totalDurationMs = resolveWaapiTotalDurationMs(anim);
  if (totalDurationMs === null || totalDurationMs <= 0) {
    return;
  }
  const rawTime = anim.currentTime;
  const initialMs =
    typeof rawTime === "number" && Number.isFinite(rawTime) ? Math.max(0, rawTime) : 0;
  try {
    const origPlay = typeof anim.play === "function" ? anim.play.bind(anim) : null;
    anim.pause();
    anim.currentTime = initialMs;
    const entry: TrackedWaapiAnim = {
      anim,
      lastTickTs: null,
      currentMs: initialMs,
      totalDurationMs,
      origPlay,
    };
    if (origPlay) {
      try {
        Object.defineProperty(anim, "play", {
          configurable: true,
          value: () => {
            if (jsTargetFps === 0) {
              restoreAnimPlay(entry);
              origPlay();
              return;
            }
            try {
              anim.pause();
            } catch {
            }
            entry.lastTickTs = null;
            trackedAnimations.add(entry);
            kickDriver?.();
          },
        });
      } catch {
      }
    }
    trackedAnimations.add(entry);
    kickDriver?.();
  } catch {
    try {
      anim.play();
    } catch {
    }
  }
}

export function setJsFrameRateCap(fps: 0 | 30 | 60) {
  jsTargetFps = fps;
  lastBatchTickTs = null;
  applyFpsDataset(fps);
  if (fps === 0) {
    resumeTrackedAnimationsNative();
    return;
  }
  if (pacerInstalled && typeof document !== "undefined" && typeof document.getAnimations === "function") {
    try {
      for (const anim of document.getAnimations()) {
        if (anim.playState === "running" && !isCssBackedAnimation(anim)) {
          captureWaapiAnimation(anim);
        }
      }
    } catch {
    }
  }
}

export function getJsFrameRateCap(): 0 | 30 | 60 {
  return jsTargetFps;
}

export interface RafHost {
  requestAnimationFrame: (cb: FrameRequestCallback) => number;
  cancelAnimationFrame: (handle: number) => void;
}

function resolveWaapiTotalDurationMs(anim: Animation): number | null {
  try {
    const timing = anim.effect?.getTiming();
    if (!timing) return null;
    const dur = typeof timing.duration === "number" ? timing.duration : Number(timing.duration);
    if (!Number.isFinite(dur) || dur <= 0) return null;
    const delay = typeof timing.delay === "number" && Number.isFinite(timing.delay) ? timing.delay : 0;
    const endDelay =
      typeof timing.endDelay === "number" && Number.isFinite(timing.endDelay) ? timing.endDelay : 0;
    const iters =
      typeof timing.iterations === "number" && timing.iterations >= 0 ? timing.iterations : 1;
    if (!Number.isFinite(iters)) return Number.POSITIVE_INFINITY;
    return Math.max(0, delay + dur * iters + endDelay);
  } catch {
    return null;
  }
}

export function installAppFrameRatePacerOnHost(
  host: RafHost | undefined,
  patchWaapi = false
): () => void {
  if (!host || typeof host.requestAnimationFrame !== "function") {
    return () => {};
  }
  if (pacerInstalled) {
    return () => {};
  }
  nativeRaf = host.requestAnimationFrame.bind(host);
  nativeCancelRaf = host.cancelAnimationFrame.bind(host);
  pacerInstalled = true;
  lastBatchTickTs = null;
  applyFpsDataset(jsTargetFps);

  const stepTrackedAnimations = (ts: number) => {
    if (trackedAnimations.size === 0) return;
    if (jsTargetFps === 0) {
      resumeTrackedAnimationsNative();
      return;
    }
    const list = Array.from(trackedAnimations);
    for (const item of list) {
      const { anim } = item;
      let state: AnimationPlayState;
      try {
        state = anim.playState;
      } catch {
        restoreAnimPlay(item);
        trackedAnimations.delete(item);
        continue;
      }
      if (state === "idle" || state === "finished") {
        restoreAnimPlay(item);
        trackedAnimations.delete(item);
        continue;
      }
      if (state === "running") {
        try {
          anim.pause();
        } catch {
        }
      }
      const rawRate = typeof anim.playbackRate === "number" && Number.isFinite(anim.playbackRate)
        ? anim.playbackRate
        : 1;
      if (item.lastTickTs === null) {
        item.lastTickTs = ts;
        continue;
      }
      const dt = Math.max(0, ts - item.lastTickTs);
      item.lastTickTs = ts;
      const nextMs = item.currentMs + dt * rawRate;
      if (rawRate >= 0 && Number.isFinite(item.totalDurationMs) && nextMs >= item.totalDurationMs) {
        restoreAnimPlay(item);
        trackedAnimations.delete(item);
        try {
          anim.currentTime = item.totalDurationMs;
          anim.finish();
        } catch {
        }
        continue;
      }
      if (rawRate < 0 && nextMs <= 0) {
        restoreAnimPlay(item);
        trackedAnimations.delete(item);
        try {
          anim.currentTime = 0;
          anim.finish();
        } catch {
        }
        continue;
      }
      item.currentMs = Math.max(0, nextMs);
      try {
        anim.currentTime = item.currentMs;
      } catch {
        restoreAnimPlay(item);
        trackedAnimations.delete(item);
      }
    }
  };

  const scheduleDriver = () => {
    if (driverNativeId !== null || !nativeRaf) return;
    if (pendingRafCallbacks.size === 0 && trackedAnimations.size === 0) return;
    driverNativeId = nativeRaf(onDriverTick);
  };
  kickDriver = scheduleDriver;

  const onDriverTick = (ts: number) => {
    driverNativeId = null;
    if (pendingRafCallbacks.size === 0 && trackedAnimations.size === 0) {
      lastBatchTickTs = null;
      return;
    }
    const minIntervalMs = jsTargetFps === 30 ? 31.0 : jsTargetFps === 60 ? 15.0 : 0;
    const due =
      minIntervalMs === 0 ||
      lastBatchTickTs === null ||
      ts - lastBatchTickTs >= minIntervalMs;

    if (due) {
      lastBatchTickTs = ts;
      stepTrackedAnimations(ts);
      if (pendingRafCallbacks.size > 0) {
        const batch = Array.from(pendingRafCallbacks.values());
        pendingRafCallbacks.clear();
        for (const cb of batch) {
          try {
            cb(ts);
          } catch {
          }
        }
      }
    }

    if (pendingRafCallbacks.size > 0 || trackedAnimations.size > 0) {
      scheduleDriver();
    } else {
      lastBatchTickTs = null;
    }
  };

  const pacedRaf = (cb: FrameRequestCallback): number => {
    const rawRaf = nativeRaf;
    if (!rawRaf) return 0;
    if (jsTargetFps === 0 && pendingRafCallbacks.size === 0) {
      return rawRaf(cb);
    }
    const handle = nextWrappedId++;
    pendingRafCallbacks.set(handle, cb);
    scheduleDriver();
    return handle;
  };

  const pacedCancelRaf = (id: number): void => {
    if (pendingRafCallbacks.delete(id)) {
      if (pendingRafCallbacks.size === 0 && trackedAnimations.size === 0 && driverNativeId !== null) {
        nativeCancelRaf?.(driverNativeId);
        driverNativeId = null;
        lastBatchTickTs = null;
      }
      return;
    }
    nativeCancelRaf?.(id);
  };

  host.requestAnimationFrame = pacedRaf;
  host.cancelAnimationFrame = pacedCancelRaf;

  if (
    patchWaapi &&
    typeof Element !== "undefined" &&
    typeof Element.prototype?.animate === "function"
  ) {
    nativeElementAnimate = Element.prototype.animate;
    const rawAnimate = nativeElementAnimate;
    Element.prototype.animate = function pacedElementAnimate(
      keyframes: Keyframe[] | PropertyIndexedKeyframes | null,
      options?: number | KeyframeAnimationOptions
    ): Animation {
      const anim = rawAnimate.call(this, keyframes, options);
      if (jsTargetFps !== 0) {
        captureWaapiAnimation(anim);
      }
      return anim;
    };
  }

  return () => {
    if (!pacerInstalled) return;
    if (driverNativeId !== null) {
      nativeCancelRaf?.(driverNativeId);
      driverNativeId = null;
    }
    kickDriver = null;
    resumeTrackedAnimationsNative();
    pendingRafCallbacks.clear();
    lastBatchTickTs = null;
    if (nativeRaf) host.requestAnimationFrame = nativeRaf;
    if (nativeCancelRaf) host.cancelAnimationFrame = nativeCancelRaf;
    if (nativeElementAnimate && typeof Element !== "undefined") {
      Element.prototype.animate = nativeElementAnimate;
      nativeElementAnimate = null;
    }
    pacerInstalled = false;
  };
}

export function installAppFrameRatePacer(): () => void {
  return installAppFrameRatePacerOnHost(typeof window !== "undefined" ? window : undefined, true);
}
