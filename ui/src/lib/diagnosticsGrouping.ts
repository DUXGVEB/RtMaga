import type { DiagnosticLogEntry } from "./types";

export interface GroupedDiagnosticLog {
  entry: DiagnosticLogEntry;
  count: number;
  latestAt: number;
}

export function groupDiagnosticLogs(
  entries: readonly DiagnosticLogEntry[]
): GroupedDiagnosticLog[] {
  const groups: GroupedDiagnosticLog[] = [];
  const indexByKey = new Map<string, number>();

  for (const entry of entries) {
    const key = `${entry.level}\0${entry.category}\0${entry.message}\0${entry.httpStatus ?? ""}\0${entry.adapter ?? entry.source ?? ""}`;
    const existingIdx = indexByKey.get(key);
    if (existingIdx === undefined) {
      indexByKey.set(key, groups.length);
      groups.push({ entry, count: 1, latestAt: entry.createdAt });
    } else {
      const target = groups[existingIdx];
      target.count += 1;
      if (entry.createdAt > target.latestAt) {
        target.latestAt = entry.createdAt;
        target.entry = entry;
      }
    }
  }

  return groups;
}

export function createClientErrorGate(
  cooldownMs = 60_000,
  burstMs = 1500,
  maxKeys = 64
): (category: string, message: string, nowMs?: number) => boolean {
  let lastAnyAt = -Infinity;
  const lastByKey = new Map<string, number>();
  const cap = Math.max(1, maxKeys);

  return (category: string, message: string, nowMs = Date.now()): boolean => {
    if (nowMs - lastAnyAt < burstMs) return false;
    const key = `${category}\0${message.slice(0, 200)}`;
    const prev = lastByKey.get(key);
    if (prev !== undefined && nowMs - prev < cooldownMs) return false;
    if (lastByKey.has(key)) {
      lastByKey.delete(key);
    } else if (lastByKey.size >= cap) {
      const oldestKey = lastByKey.keys().next().value;
      if (oldestKey !== undefined) {
        lastByKey.delete(oldestKey);
      }
    }
    lastAnyAt = nowMs;
    lastByKey.set(key, nowMs);
    return true;
  };
}
