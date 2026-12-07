/**
 * Helpers for treating superseded chapter loads and explicit cancellations as benign.
 *
 * Genuine network, parser, and source failures must still reach the Reader error UI —
 * only an explicit cancellation signal or a stale generation is ignored.
 */

/** Minimum structural shape of the errors delivered across the Tauri IPC boundary. */
interface ChapterErrorLike {
  kind?: unknown;
  code?: unknown;
}

function asErrorRecord(error: unknown): ChapterErrorLike | null {
  if (typeof error === "string") {
    try {
      const parsed: unknown = JSON.parse(error);
      return typeof parsed === "object" && parsed !== null
        ? (parsed as ChapterErrorLike)
        : null;
    } catch {
      return null;
    }
  }
  return typeof error === "object" && error !== null ? (error as ChapterErrorLike) : null;
}

/** Returns true only for explicit cancellation, never for a generic failure message. */
export function isChapterCancellation(error: unknown): boolean {
  if (error instanceof Error && error.name === "AbortError") return true;
  const record = asErrorRecord(error);
  if (!record) return false;
  const kind = typeof record.kind === "string" ? record.kind.trim().toLowerCase() : "";
  const code = typeof record.code === "string" ? record.code.trim().toLowerCase() : "";
  return (
    kind === "cancelled" ||
    code === "cancelled" ||
    code === "request_cancelled"
  );
}

/** A response from an older load must never mutate the current chapter's state. */
export function isStaleChapterLoad(generation: number, currentGeneration: number): boolean {
  return generation !== currentGeneration;
}

/** Process-lifetime monotonic request ID generator preventing cross-mount IPC abort collisions. */
let globalChapterRequestSeq = 0;

export function nextChapterRequestId(): number {
  globalChapterRequestSeq += 1;
  return globalChapterRequestSeq;
}

/**
 * Decides whether a chapter-load rejection should be silently discarded.
 * Used by the Reader catch handler so only benign cancellations are suppressed.
 */
export function shouldIgnoreChapterLoadFailure(
  error: unknown,
  generation: number,
  currentGeneration: number,
): boolean {
  return isStaleChapterLoad(generation, currentGeneration) || isChapterCancellation(error);
}
