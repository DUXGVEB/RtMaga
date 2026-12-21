// Copyright (c) 2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

import type { NavDestination } from "./types";

export const DEFAULT_NAV_ORDER: readonly NavDestination[] = [
  "home",
  "sources",
  "bookmarks",
  "history",
  "settings",
];

export function normalizeNavOrder(raw?: readonly NavDestination[] | null): NavDestination[] {
  const out: NavDestination[] = [];
  if (Array.isArray(raw)) {
    for (const item of raw) {
      if (DEFAULT_NAV_ORDER.includes(item) && !out.includes(item)) {
        out.push(item);
      }
    }
  }
  for (const fallback of DEFAULT_NAV_ORDER) {
    if (!out.includes(fallback)) {
      out.push(fallback);
    }
  }
  return out;
}

export function moveNavDestination(
  raw: readonly NavDestination[],
  index: number,
  delta: -1 | 1
): NavDestination[] {
  const current = normalizeNavOrder(raw);
  const target = index + delta;
  if (index < 0 || index >= current.length || target < 0 || target >= current.length) {
    return current;
  }
  const next = [...current];
  const [moved] = next.splice(index, 1);
  next.splice(target, 0, moved);
  return next;
}
