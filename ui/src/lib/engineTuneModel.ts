export const ENGINE_LEVEL_MIN = -40;
export const ENGINE_LEVEL_MAX = 40;
export const ROLLER_HOLD_MS = 200;
export const ROLLER_STEP_PX = 26;
export const PREVIEW_MAX_VISIBLE_IMAGES = 10;

export type EngineKind = "manga" | "source" | "chapter";

export interface TargetSpec {
  key: string;
  requiredSamples: number;
}

export const MANGA_TARGET_SPECS: readonly TargetSpec[] = [
  { key: "story_images", requiredSamples: 2 },
  { key: "title", requiredSamples: 1 },
  { key: "cover", requiredSamples: 1 },
  { key: "tags", requiredSamples: 1 },
  { key: "chapter_list", requiredSamples: 1 },
  { key: "prev_chapter", requiredSamples: 1 },
  { key: "next_chapter", requiredSamples: 1 },
  { key: "home_button", requiredSamples: 1 },
] as const;

export const SOURCE_TARGET_SPECS: readonly TargetSpec[] = [
  { key: "manga_cards", requiredSamples: 2 },
  { key: "title", requiredSamples: 1 },
  { key: "cover", requiredSamples: 1 },
  { key: "next_page", requiredSamples: 1 },
  { key: "tag_filter", requiredSamples: 1 },
  { key: "search_box", requiredSamples: 1 },
] as const;

export function getTargetSpecs(kind: EngineKind): readonly TargetSpec[] {
  if (kind === "manga") return MANGA_TARGET_SPECS;
  if (kind === "source") return SOURCE_TARGET_SPECS;
  return [];
}

export function clampEngineLevel(level: number): number {
  const rounded = Math.round(level);
  if (rounded < ENGINE_LEVEL_MIN) return ENGINE_LEVEL_MIN;
  if (rounded > ENGINE_LEVEL_MAX) return ENGINE_LEVEL_MAX;
  return rounded;
}

export function formatEngineLevel(level: number): string {
  const clamped = clampEngineLevel(level);
  if (clamped > 0) return `+${clamped}`;
  return String(clamped);
}

export interface RollerGestureState {
  pointerActive: boolean;
  unlocked: boolean;
  startTimeMs: number;
  anchorY: number;
  startLevel: number;
  draftLevel: number;
}

export function createRollerGesture(level: number): RollerGestureState {
  const clamped = clampEngineLevel(level);
  return {
    pointerActive: false,
    unlocked: false,
    startTimeMs: 0,
    anchorY: 0,
    startLevel: clamped,
    draftLevel: clamped,
  };
}

export function rollerPointerDown(
  state: RollerGestureState,
  clientY: number,
  nowMs: number,
  currentLevel: number
): RollerGestureState {
  const clamped = clampEngineLevel(currentLevel);
  return {
    pointerActive: true,
    unlocked: false,
    startTimeMs: nowMs,
    anchorY: clientY,
    startLevel: clamped,
    draftLevel: clamped,
  };
}

export function rollerPointerMove(
  state: RollerGestureState,
  clientY: number,
  nowMs: number
): RollerGestureState {
  if (!state.pointerActive) return state;
  const elapsed = nowMs - state.startTimeMs;
  if (!state.unlocked) {
    if (elapsed < ROLLER_HOLD_MS) {
      return state;
    }
    return {
      ...state,
      unlocked: true,
      anchorY: clientY,
    };
  }
  const deltaY = state.anchorY - clientY;
  const steps = Math.trunc(deltaY / ROLLER_STEP_PX);
  const nextLevel = clampEngineLevel(state.startLevel + steps);
  if (nextLevel === state.draftLevel) return state;
  return {
    ...state,
    draftLevel: nextLevel,
  };
}

export function rollerPointerUp(state: RollerGestureState): {
  nextState: RollerGestureState;
  changed: boolean;
  proposedLevel: number;
} {
  const changed = state.pointerActive && state.unlocked && state.draftLevel !== state.startLevel;
  const proposedLevel = changed ? state.draftLevel : state.startLevel;
  return {
    nextState: {
      pointerActive: false,
      unlocked: false,
      startTimeMs: 0,
      anchorY: 0,
      startLevel: state.startLevel,
      draftLevel: proposedLevel,
    },
    changed,
    proposedLevel,
  };
}

export function canCommitRollerDraft(savedLevel: number, draftLevel: number): boolean {
  return clampEngineLevel(draftLevel) !== clampEngineLevel(savedLevel);
}

export function commitRollerDraft(
  savedLevel: number,
  draftLevel: number
): {
  shouldConfirm: boolean;
  proposedLevel: number;
} {
  const proposedLevel = clampEngineLevel(draftLevel);
  return {
    shouldConfirm: proposedLevel !== clampEngineLevel(savedLevel),
    proposedLevel,
  };
}

export interface UndoTrackerState {
  activeLevel: number;
  undoLevel: number | null;
}

export function confirmLevelWithUndo(
  state: UndoTrackerState,
  confirmedLevel: number
): UndoTrackerState {
  const next = clampEngineLevel(confirmedLevel);
  if (next === state.activeLevel) return state;
  return {
    activeLevel: next,
    undoLevel: state.activeLevel,
  };
}

export function applySingleUndo(state: UndoTrackerState): UndoTrackerState {
  if (state.undoLevel === null) return state;
  return {
    activeLevel: clampEngineLevel(state.undoLevel),
    undoLevel: null,
  };
}

export function canUseUndo(state: UndoTrackerState): boolean {
  return state.undoLevel !== null;
}

export interface PreviewLayoutSlice<T> {
  visible: T[];
  overflowCount: number;
  overflowLabel: string | null;
}

export function slicePreviewImages<T>(items: readonly T[]): PreviewLayoutSlice<T> {
  const visible = items.slice(0, PREVIEW_MAX_VISIBLE_IMAGES);
  const overflowCount = Math.max(0, items.length - PREVIEW_MAX_VISIBLE_IMAGES);
  return {
    visible,
    overflowCount,
    overflowLabel: overflowCount > 0 ? `+${overflowCount}` : null,
  };
}

export interface CanvasWarningButtonTheme {
  continueOrder: "left";
  cancelOrder: "right";
  cancelIsPrimary: true;
  cancelBg: string;
  cancelFg: string;
}

export function getCanvasWarningButtonTheme(
  resolvedTheme: "light" | "dark"
): CanvasWarningButtonTheme {
  if (resolvedTheme === "dark") {
    return {
      continueOrder: "left",
      cancelOrder: "right",
      cancelIsPrimary: true,
      cancelBg: "#ffffff",
      cancelFg: "#111111",
    };
  }
  return {
    continueOrder: "left",
    cancelOrder: "right",
    cancelIsPrimary: true,
    cancelBg: "#111111",
    cancelFg: "#ffffff",
  };
}

export interface TapVsScrollSample {
  downX: number;
  downY: number;
  upX: number;
  upY: number;
  durationMs: number;
  touchSlopPx: number;
  multiTouch?: boolean;
}

export function isValidTargetTap(sample: TapVsScrollSample): boolean {
  if (sample.multiTouch) return false;
  if (sample.durationMs < 0 || sample.durationMs >= 450) return false;
  const dist = Math.hypot(sample.upX - sample.downX, sample.upY - sample.downY);
  return dist <= sample.touchSlopPx;
}

export interface TaskGateState {
  running: boolean;
  activeSeq: number;
}

export function tryBeginSingleTask(state: TaskGateState): {
  accepted: boolean;
  seq: number;
  next: TaskGateState;
} {
  if (state.running) {
    return { accepted: false, seq: state.activeSeq, next: state };
  }
  const seq = state.activeSeq + 1;
  return {
    accepted: true,
    seq,
    next: { running: true, activeSeq: seq },
  };
}

export function isLateResult(state: TaskGateState, resultSeq: number): boolean {
  return resultSeq !== state.activeSeq;
}

export function formatElapsedTimer(elapsedSecs: number): string {
  const safe = Math.max(0, Math.floor(elapsedSecs));
  const mins = Math.floor(safe / 60);
  const secs = safe % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export function resolvePreviewImageSrc(
  raw: string,
  toProxyUrl: (token: string) => string
): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  if (/^(?:https?:|data:|blob:|img:|http:\/\/img\.localhost\/)/i.test(trimmed)) {
    return trimmed;
  }
  return toProxyUrl(trimmed);
}

export function clearPickedTargetSamples<T>(
  picked: Readonly<Record<string, readonly T[]>>,
  targetKey: string
): Record<string, T[]> {
  const next: Record<string, T[]> = {};
  for (const [k, items] of Object.entries(picked)) {
    if (k !== targetKey && items.length > 0) {
      next[k] = [...items];
    }
  }
  return next;
}

export function hasPickedSamples<T>(picked: Readonly<Record<string, readonly T[]>>): boolean {
  for (const items of Object.values(picked)) {
    if (items.length > 0) return true;
  }
  return false;
}
