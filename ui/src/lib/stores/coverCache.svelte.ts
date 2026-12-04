import { imgProxyUrl } from "../api";

const MAX_COVER_CACHE_BYTES = 50 * 1024 * 1024; // 50 MiB aligned with backend cover_ram
const DEFAULT_COVER_ESTIMATE_BYTES = 128 * 1024; // ~128 KiB average 360p cover
const PREFETCH_CONCURRENCY = 4;
const MAX_PREFETCH_QUEUE = 80;

interface CoverEntry {
  seriesId: number;
  coverToken: string;
  bytes: number;
}

class CoverCacheStore {
  private entries = new Map<number, CoverEntry>();
  private decodedTokens = new Set<string>();
  private inFlightTokens = new Set<string>();
  private queue: Array<{ id: number; token: string }> = [];
  private activePrefetches = 0;
  private totalBytes = 0;

  isDecoded(seriesId: number, coverToken: string | null | undefined): boolean {
    if (!coverToken) return false;
    if (this.decodedTokens.has(coverToken)) return true;
    const entry = this.entries.get(seriesId);
    if (!entry || entry.coverToken !== coverToken) return false;
    this.entries.delete(seriesId);
    this.entries.set(seriesId, entry);
    return true;
  }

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
      if (existing.coverToken !== coverToken) {
        this.decodedTokens.delete(existing.coverToken);
      }
      this.entries.delete(seriesId);
    }

    this.entries.set(seriesId, { seriesId, coverToken, bytes });
    this.decodedTokens.add(coverToken);
    this.totalBytes += bytes;
    this.evictIfNeeded();
  }

  prefetchTokens(items: ReadonlyArray<{ id: number; token: string | null | undefined }>): void {
    if (typeof Image === "undefined" || items.length === 0) return;
    for (const item of items) {
      const token = item.token?.trim();
      if (!token) continue;
      if (this.decodedTokens.has(token) || this.inFlightTokens.has(token)) continue;
      if (this.queue.length >= MAX_PREFETCH_QUEUE) break;
      if (this.queue.some((q) => q.token === token)) continue;
      this.queue.push({ id: item.id, token });
    }
    this.pumpPrefetch();
  }

  private pumpPrefetch(): void {
    while (this.activePrefetches < PREFETCH_CONCURRENCY && this.queue.length > 0) {
      const next = this.queue.shift();
      if (!next) break;
      if (this.decodedTokens.has(next.token) || this.inFlightTokens.has(next.token)) {
        continue;
      }
      this.inFlightTokens.add(next.token);
      this.activePrefetches += 1;

      const img = new Image();
      img.decoding = "async";
      const finish = (ok: boolean) => {
        this.inFlightTokens.delete(next.token);
        this.activePrefetches = Math.max(0, this.activePrefetches - 1);
        if (ok) {
          this.markDecoded(next.id, next.token);
        }
        img.onload = null;
        img.onerror = null;
        this.pumpPrefetch();
      };
      img.onload = () => finish(true);
      img.onerror = () => finish(false);
      img.src = imgProxyUrl(next.token);
    }
  }

  invalidate(seriesId: number): void {
    const existing = this.entries.get(seriesId);
    if (!existing) return;
    this.totalBytes -= existing.bytes;
    this.decodedTokens.delete(existing.coverToken);
    this.entries.delete(seriesId);
  }

  clear(): void {
    this.entries.clear();
    this.decodedTokens.clear();
    this.queue = [];
    this.totalBytes = 0;
  }

  private evictIfNeeded(): void {
    while (this.totalBytes > MAX_COVER_CACHE_BYTES && this.entries.size > 0) {
      const oldestKey = this.entries.keys().next().value;
      if (oldestKey === undefined) break;
      const oldest = this.entries.get(oldestKey);
      if (oldest) {
        this.totalBytes -= oldest.bytes;
        this.decodedTokens.delete(oldest.coverToken);
      }
      this.entries.delete(oldestKey);
    }
  }
}

export const coverCache = new CoverCacheStore();
