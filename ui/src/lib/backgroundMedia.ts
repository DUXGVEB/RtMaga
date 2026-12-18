import type { BackgroundMediaKind, CustomBackgroundSettings } from "./types.ts";

function usesHttpLocalhostBgScheme(): boolean {
  if (typeof document !== "undefined" && document.documentElement?.dataset?.platform === "android") {
    return true;
  }
  if (typeof window !== "undefined") {
    const host = window.location?.hostname ?? "";
    const proto = window.location?.protocol ?? "";
    if (
      (host === "tauri.localhost" || host.endsWith(".localhost")) &&
      (proto === "http:" || proto === "https:")
    ) {
      return true;
    }
  }
  if (typeof navigator !== "undefined" && /android/i.test(navigator.userAgent ?? "")) {
    return true;
  }
  return false;
}

export const DEFAULT_BACKGROUND_BLUR_PX = 6;
export const MAX_BACKGROUND_BLUR_PX = 24;
export const IMAGE_WARN_LONG_SIDE = 3840;
export const IMAGE_WARN_SHORT_SIDE = 2160;
export const VIDEO_WARN_LONG_SIDE = 2560;
export const VIDEO_WARN_SHORT_SIDE = 1440;
export const VIDEO_WARN_MIN_FPS = 59.5;

export const DEFAULT_CUSTOM_BACKGROUND: CustomBackgroundSettings = {
  kind: "none",
  fileName: null,
  mimeType: null,
  revision: 0,
  lightBlurPx: DEFAULT_BACKGROUND_BLUR_PX,
  darkBlurPx: DEFAULT_BACKGROUND_BLUR_PX,
  videoMuted: true,
};

export function clampBlurPx(raw: unknown, fallback = DEFAULT_BACKGROUND_BLUR_PX): number {
  const num = Number(raw);
  if (!Number.isFinite(num)) return fallback;
  return Math.max(0, Math.min(MAX_BACKGROUND_BLUR_PX, Math.round(num)));
}

export function normalizeCustomBackground(
  raw?: Partial<CustomBackgroundSettings> | null
): CustomBackgroundSettings {
  const kind: BackgroundMediaKind =
    raw?.kind === "image" || raw?.kind === "video" ? raw.kind : "none";
  const fileName =
    typeof raw?.fileName === "string" && raw.fileName.trim().length > 0
      ? raw.fileName.trim()
      : null;
  const mimeType =
    typeof raw?.mimeType === "string" && raw.mimeType.trim().length > 0
      ? raw.mimeType.trim()
      : null;
  const revision =
    typeof raw?.revision === "number" && Number.isFinite(raw.revision) && raw.revision >= 0
      ? Math.floor(raw.revision)
      : 0;
  const lightBlurPx = clampBlurPx(raw?.lightBlurPx, DEFAULT_BACKGROUND_BLUR_PX);
  const darkBlurPx = clampBlurPx(raw?.darkBlurPx, DEFAULT_BACKGROUND_BLUR_PX);
  const videoMuted = typeof raw?.videoMuted === "boolean" ? raw.videoMuted : true;

  if (kind === "none" || !fileName) {
    return {
      kind: "none",
      fileName: null,
      mimeType: null,
      revision,
      lightBlurPx,
      darkBlurPx,
      videoMuted,
    };
  }
  return {
    kind,
    fileName,
    mimeType,
    revision,
    lightBlurPx,
    darkBlurPx,
    videoMuted,
  };
}

export function bgMediaUrl(
  scope: "active" | "staging",
  fileName: string,
  revision?: number
): string {
  const usesHttpLocalhost = usesHttpLocalhostBgScheme();
  const base = usesHttpLocalhost
    ? `http://bgmedia.localhost/${scope}/${encodeURIComponent(fileName)}`
    : `bgmedia://localhost/${scope}/${encodeURIComponent(fileName)}`;
  return revision !== undefined && revision > 0 ? `${base}?v=${revision}` : base;
}

export function needsBackgroundPerformanceWarning(
  kind: BackgroundMediaKind,
  width: number,
  height: number,
  fps?: number | null
): boolean {
  const longSide = Math.max(width, height);
  const shortSide = Math.min(width, height);
  if (kind === "image") {
    return longSide >= IMAGE_WARN_LONG_SIDE || shortSide >= IMAGE_WARN_SHORT_SIDE;
  }
  if (kind === "video") {
    return (
      longSide >= VIDEO_WARN_LONG_SIDE ||
      shortSide >= VIDEO_WARN_SHORT_SIDE ||
      (typeof fps === "number" && Number.isFinite(fps) && fps >= VIDEO_WARN_MIN_FPS)
    );
  }
  return false;
}

export interface CropGeometry {
  displayW: number;
  displayH: number;
  maxOffsetX: number;
  maxOffsetY: number;
  offsetX: number;
  offsetY: number;
  sx: number;
  sy: number;
  sw: number;
  sh: number;
}

/**
 * Computes cover-fitted image dimensions, clamped pan offsets, and exact source-pixel
 * crop coordinates matching the visible frame.
 */
export function computeCropGeometry(
  naturalW: number,
  naturalH: number,
  frameW: number,
  frameH: number,
  zoom: number,
  offsetX: number,
  offsetY: number
): CropGeometry {
  const safeNatW = Math.max(1, naturalW);
  const safeNatH = Math.max(1, naturalH);
  const safeFrameW = Math.max(1, frameW);
  const safeFrameH = Math.max(1, frameH);
  const safeZoom = Math.max(1, Math.min(4, Number.isFinite(zoom) ? zoom : 1));

  const coverScale = Math.max(safeFrameW / safeNatW, safeFrameH / safeNatH);
  const effectiveScale = coverScale * safeZoom;
  const displayW = safeNatW * effectiveScale;
  const displayH = safeNatH * effectiveScale;

  const maxOffsetX = Math.max(0, (displayW - safeFrameW) / 2);
  const maxOffsetY = Math.max(0, (displayH - safeFrameH) / 2);
  const clampedX = Math.max(-maxOffsetX, Math.min(maxOffsetX, offsetX)) || 0;
  const clampedY = Math.max(-maxOffsetY, Math.min(maxOffsetY, offsetY)) || 0;

  const imgLeft = (safeFrameW - displayW) / 2 + clampedX;
  const imgTop = (safeFrameH - displayH) / 2 + clampedY;

  const rawSx = -imgLeft / effectiveScale;
  const rawSy = -imgTop / effectiveScale;
  const rawSw = safeFrameW / effectiveScale;
  const rawSh = safeFrameH / effectiveScale;

  const sw = Math.min(safeNatW, Math.max(1, rawSw));
  const sh = Math.min(safeNatH, Math.max(1, rawSh));
  const sx = Math.max(0, Math.min(safeNatW - sw, rawSx));
  const sy = Math.max(0, Math.min(safeNatH - sh, rawSy));

  return {
    displayW,
    displayH,
    maxOffsetX,
    maxOffsetY,
    offsetX: clampedX,
    offsetY: clampedY,
    sx,
    sy,
    sw,
    sh,
  };
}
