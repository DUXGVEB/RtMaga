export const COVER_PENDING_TIMEOUT_MS = 15_000;
export const COVER_ZOOM_MAT_PX = 32;

export interface ZoomImageConstraints {
  maxWidthPx: number;
  maxHeightPx: number;
  aspectRatio: number;
}

export function computeZoomStageMaxWidthPx(naturalWidth: number | null): number | null {
  if (naturalWidth === null || !Number.isFinite(naturalWidth) || naturalWidth <= 0) {
    return null;
  }
  return Math.floor(naturalWidth) + COVER_ZOOM_MAT_PX;
}

export function isCoverPendingActive(
  startedAt: number | undefined,
  nowMs: number,
  timeoutMs = COVER_PENDING_TIMEOUT_MS
): boolean {
  if (startedAt === undefined || !Number.isFinite(startedAt)) return false;
  return nowMs - startedAt < timeoutMs;
}

export function remainingCoverPendingMs(
  startedAt: number | undefined,
  nowMs: number,
  timeoutMs = COVER_PENDING_TIMEOUT_MS
): number {
  if (startedAt === undefined || !Number.isFinite(startedAt)) return 0;
  return Math.max(0, timeoutMs - (nowMs - startedAt));
}

export function computeZoomImageConstraints(
  naturalWidth: number,
  naturalHeight: number
): ZoomImageConstraints | null {
  if (
    !Number.isFinite(naturalWidth) ||
    !Number.isFinite(naturalHeight) ||
    naturalWidth <= 0 ||
    naturalHeight <= 0
  ) {
    return null;
  }
  return {
    maxWidthPx: Math.floor(naturalWidth),
    maxHeightPx: Math.floor(naturalHeight),
    aspectRatio: naturalWidth / naturalHeight,
  };
}
