export const DECK_DRAG_UNIT_PX = 120;
export const DECK_SWITCH_DISTANCE = 0.94;
export const DECK_SPIN_DURATION_MS = 3800;
export const DECK_SPIN_EASE_POWER = 4;
export const DECK_SNAP_EASE_POWER = 3;
export const DECK_TAP_DURATION_MS = 350;
const MIN_SPIN_STEPS = 28;
const FLING_PROJECTION_MS = 320;
const MAX_RECENT_BLOCKED = 4;

export interface DeckCardStyle {
  offset: number;
  scale: number;
  blur: number;
  brightness: number;
  opacity: number;
  zIndex: number;
}

export function clampNumber(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

export function wrapIndex(value: number, size: number): number {
  return size > 0 ? ((value % size) + size) % size : 0;
}

export function canDriveDeck(size: number): boolean {
  return size > 1;
}

function getLeftReach(size: number): number {
  return Math.floor((size - 1) / 2) + 0.5;
}

export function getDeckDistance(index: number, position: number, size: number): number {
  const leftReach = getLeftReach(size);
  return wrapIndex(index - position + leftReach, size) - leftReach;
}

export function getDeckCardStyle(
  index: number,
  position: number,
  size: number,
  activeIndex: number,
  cardWidth: number
): DeckCardStyle {
  const distance = getDeckDistance(index, position, size);
  const reach = distance < 0 ? getLeftReach(size) : size - getLeftReach(size);
  const seamFactor = clampNumber((reach - Math.abs(distance)) * 2, 0, 1);
  const depth = Math.abs(distance) * seamFactor + (size / 2) * (1 - seamFactor);
  const isActive = index === activeIndex;
  return {
    offset: Math.sign(distance) * cardWidth * 0.75 * (1 - Math.pow(0.6, depth)) * seamFactor,
    scale: 1 - 0.07 * Math.min(depth, 5),
    blur: isActive ? 0 : Math.round(Math.min(6, 2 + 0.5 * depth * depth) * 2) / 2,
    brightness: isActive ? 1 : 1 - 0.11 * clampNumber(depth, 1, 4),
    opacity: isActive ? 1 : clampNumber(5 - depth, 0, 1),
    zIndex: isActive ? 2000 : 1000 - Math.round(depth * 100),
  };
}

export function getNextAnchor(position: number, anchor: number): number {
  return Math.abs(position - anchor) >= DECK_SWITCH_DISTANCE ? Math.round(position) : anchor;
}

export function getSpinTarget(position: number, winnerIndex: number, size: number): number {
  const start = Math.round(position);
  const rounds = Math.ceil(MIN_SPIN_STEPS / size);
  return start + wrapIndex(winnerIndex - start, size) + size * rounds;
}

export function getReleaseMotion(position: number, velocity: number): { target: number; duration: number } {
  const target = Math.round(position + velocity * FLING_PROJECTION_MS);
  const duration = velocity ? clampNumber(Math.abs((3 * (target - position)) / velocity), 250, 2000) : 300;
  return { target, duration };
}

export function easeOutPower(progress: number, power: number): number {
  return 1 - Math.pow(1 - clampNumber(progress, 0, 1), power);
}

export function pickWinnerIndex(
  ids: readonly number[],
  recentIds: readonly number[],
  rng: () => number = Math.random
): number {
  if (ids.length === 0) return -1;
  const blockedCount = ids.length > 2 ? Math.min(MAX_RECENT_BLOCKED, ids.length - 2) : 0;
  const blocked = new Set(recentIds.filter((id) => ids.includes(id)).slice(0, blockedCount));
  const candidates = ids.filter((id) => !blocked.has(id));
  return ids.indexOf(candidates[Math.floor(rng() * candidates.length)]);
}
