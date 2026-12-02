const MAX_COVER_CACHE_BYTES = 50 * 1024 * 1024; // 50 MiB aligned with backend cover_ram
const DEFAULT_COVER_ESTIMATE_BYTES = 128 * 1024; // ~128 KiB average 360p cover

interface CoverEntry {
  seriesId: number;
  coverToken: string;
  bytes: number;
}

class CoverCacheStore {
  private entries = new Map<number, CoverEntry>();
  private totalBytes = 0;

  /**
   * Check whether a series cover is already decoded in memory for the given token.
   * Updates LRU recency on hit.
   */
  isDecoded(seriesId: number, coverToken: string | null | undefined): boolean {
    if (!coverToken) return false;
    const entry = this.entries.get(seriesId);
    if (!entry || entry.coverToken !== coverToken) return false;
    // Refresh LRU position
    this.entries.delete(seriesId);
    this.entries.set(seriesId, entry);
    return true;
  }

  /**
   * Mark a series cover token as decoded and ready for 0ms paint.
   */
  markDecoded(
    seriesId: number,
    coverToken: string | null | undefined,
    estimatedBytes = DEFAULT_COVER_ESTIMATE_BYTES
  ): void {
    if (!coverToken) return;
    const bytes = Math.max(1024, estimatedBytes);
    const existing = this.entries.get(seriesId);
    if (existing) {
      this.totalBytes -= existing.bytes;
      this.entries.delete(seriesId);
    }

    this.entries.set(seriesId, { seriesId, coverToken, bytes });
    this.totalBytes += bytes;
    this.evictIfNeeded();
  }

  /**
   * Remove a series entry (e.g. on cover load error or cover refresh).
   */
  invalidate(seriesId: number): void {
    const existing = this.entries.get(seriesId);
    if (!existing) return;
    this.totalBytes -= existing.bytes;
    this.entries.delete(seriesId);
  }

  clear(): void {
    this.entries.clear();
    this.totalBytes = 0;
  }

  private evictIfNeeded(): void {
    while (this.totalBytes > MAX_COVER_CACHE_BYTES && this.entries.size > 0) {
      const oldestKey = this.entries.keys().next().value;
      if (oldestKey === undefined) break;
      const oldest = this.entries.get(oldestKey);
      if (oldest) {
        this.totalBytes -= oldest.bytes;
      }
      this.entries.delete(oldestKey);
    }
  }
}

export const coverCache = new CoverCacheStore();
