import type {
  ReadingNotificationPrivacyMode,
  ReadingProgressNotificationInput,
} from "./types.ts";

export type ReadingProgressDedupeInput = Omit<ReadingProgressNotificationInput, "labels">;

export function buildReadingProgressDedupeKey(
  snapshot: ReadingProgressDedupeInput,
  language: string,
  privacyMode: ReadingNotificationPrivacyMode,
  nextChapterThreshold = 0.95
): string {
  const pct = Math.min(100, Math.max(0, Math.round((snapshot.progressRatio || 0) * 100)));
  const aboveNext =
    snapshot.progressRatio > nextChapterThreshold && Boolean(snapshot.nextChapterUrl?.trim());
  return [
    snapshot.mangaId,
    snapshot.chapterUrl.trim(),
    snapshot.chapterName.trim(),
    snapshot.pageIndex,
    snapshot.totalPages,
    pct,
    snapshot.isActiveReading ? 1 : 0,
    aboveNext ? 1 : 0,
    snapshot.nextChapterUrl?.trim() ?? "",
    snapshot.coverToken?.trim() ?? "",
    privacyMode,
    language.trim(),
  ].join("\0");
}
