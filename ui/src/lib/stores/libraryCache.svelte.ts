import { COVER_PENDING_TIMEOUT_MS } from "../coverPending";
import type { CachedMangaMeta } from "../depthCarouselMath";
import { coverCache } from "./coverCache.svelte";
import type {
  BookmarkItemView,
  BookmarkSort,
  HistoryItemView,
  MangaView,
  SavedSourceView,
  VisibilityFilter,
} from "../types";

const MAX_META_CACHE_ENTRIES = 320;
const MAX_MANGA_DETAIL_CACHE = 24;
const MAX_PENDING_SEEDS = 32;

export interface PendingMangaSeed {
  tempId: number;
  url: string;
  title: string;
  coverToken: string | null;
  site: string;
  genres: string[];
  status: string | null;
  latestChapter: string | null;
}

export interface MangaPreviewSeed {
  id: number;
  title: string;
  coverToken: string | null;
  coverPending?: boolean;
  site: string;
  isCompleted?: boolean;
  unreadCount?: number;
  bookmarked?: boolean;
  hidden?: boolean;
}

class LibraryCacheStore {
  history = $state<HistoryItemView[]>([]);
  historyLoaded = $state(false);
  bookmarksBySort = $state<Partial<Record<BookmarkSort, BookmarkItemView[]>>>({});
  bookmarksLoaded = $state<Partial<Record<BookmarkSort, boolean>>>({});
  sourcesByScope = $state<Partial<Record<VisibilityFilter, SavedSourceView[]>>>({});
  sourcesLoaded = $state<Partial<Record<VisibilityFilter, boolean>>>({});
  mangaMetaById = $state<Record<number, CachedMangaMeta>>({});
  mangaPreviewById = $state<Record<number, MangaPreviewSeed>>({});
  mangaDetailById = $state<Record<number, MangaView>>({});
  coverPendingStartedAt = $state<Record<number, number>>({});
  coverPendingTimedOut = $state<Record<number, boolean>>({});
  private coverPendingTimers = new Map<number, ReturnType<typeof setTimeout>>();
  private resolvedCoversById = new Map<number, string>();
  private mangaDetailOrder: number[] = [];
  private nextPendingId = -1;
  private pendingMangaById = new Map<number, PendingMangaSeed>();
  private resolvedPendingIds = new Map<number, number>();
  private bgRefreshNeededIds = new Set<number>();

  registerPendingManga(seed: Omit<PendingMangaSeed, "tempId">): number {
    for (const existing of this.pendingMangaById.values()) {
      if (existing.url === seed.url) {
        const resolved = this.resolvedPendingIds.get(existing.tempId);
        if (resolved !== undefined) return resolved;
        this.pendingMangaById.set(existing.tempId, { ...seed, tempId: existing.tempId });
        return existing.tempId;
      }
    }
    const tempId = this.nextPendingId--;
    this.pendingMangaById.set(tempId, { ...seed, tempId });
    if (this.pendingMangaById.size > MAX_PENDING_SEEDS) {
      const oldestKey = this.pendingMangaById.keys().next().value;
      if (oldestKey !== undefined) {
        this.pendingMangaById.delete(oldestKey);
        this.resolvedPendingIds.delete(oldestKey);
      }
    }
    return tempId;
  }

  getPendingManga(tempId: number): PendingMangaSeed | null {
    return this.pendingMangaById.get(tempId) ?? null;
  }

  bindPendingResolvedId(tempId: number, realId: number) {
    if (tempId < 0 && realId > 0) {
      this.resolvedPendingIds.set(tempId, realId);
    }
  }

  getResolvedPendingId(tempId: number): number | null {
    return this.resolvedPendingIds.get(tempId) ?? null;
  }

  markNeedsBackgroundRefresh(id: number) {
    if (id > 0) {
      this.bgRefreshNeededIds.add(id);
    }
  }

  consumeNeedsBackgroundRefresh(id: number): boolean {
    return this.bgRefreshNeededIds.delete(id);
  }

  private clearCoverPendingTimer(mangaId: number) {
    const existing = this.coverPendingTimers.get(mangaId);
    if (existing !== undefined) {
      clearTimeout(existing);
      this.coverPendingTimers.delete(mangaId);
    }
  }

  private clearCoverPendingState(mangaId: number) {
    this.clearCoverPendingTimer(mangaId);
    if (this.coverPendingStartedAt[mangaId] !== undefined) {
      const next = { ...this.coverPendingStartedAt };
      delete next[mangaId];
      this.coverPendingStartedAt = next;
    }
    if (this.coverPendingTimedOut[mangaId]) {
      const next = { ...this.coverPendingTimedOut };
      delete next[mangaId];
      this.coverPendingTimedOut = next;
    }
  }

  syncCoverPending(
    mangaId: number,
    pending: boolean | undefined,
    coverToken: string | null
  ) {
    if (mangaId <= 0) return;
    if (coverToken || !pending) {
      this.clearCoverPendingState(mangaId);
      return;
    }
    if (this.coverPendingTimedOut[mangaId]) {
      return;
    }
    if (this.coverPendingStartedAt[mangaId] === undefined) {
      this.coverPendingStartedAt = { ...this.coverPendingStartedAt, [mangaId]: Date.now() };
      this.clearCoverPendingTimer(mangaId);
      const timer = setTimeout(() => {
        this.coverPendingTimers.delete(mangaId);
        this.coverPendingTimedOut = { ...this.coverPendingTimedOut, [mangaId]: true };
      }, COVER_PENDING_TIMEOUT_MS);
      this.coverPendingTimers.set(mangaId, timer);
    }
  }

  isCoverLoaderActive(
    mangaId: number,
    fallbackPending = false,
    coverToken: string | null = null
  ): boolean {
    if (coverToken) return false;
    if (mangaId > 0 && this.coverPendingTimedOut[mangaId]) return false;
    if (mangaId > 0 && this.coverPendingStartedAt[mangaId] !== undefined) return true;
    return Boolean(fallbackPending);
  }

  private mergeLiveCover(
    mangaId: number,
    coverToken: string | null,
    coverPending: boolean | undefined
  ): { coverToken: string | null; coverPending: boolean } {
    if (coverToken) {
      return { coverToken, coverPending: false };
    }
    const liveToken = mangaId > 0 ? this.resolvedCoversById.get(mangaId) ?? null : null;
    if (liveToken) {
      return { coverToken: liveToken, coverPending: false };
    }
    return { coverToken: null, coverPending: Boolean(coverPending) };
  }

  setHistory(items: HistoryItemView[]) {
    const normalized = items.map((item) => {
      const merged = this.mergeLiveCover(item.mangaId, item.coverToken, item.coverPending);
      if (merged.coverToken === item.coverToken && merged.coverPending === Boolean(item.coverPending)) {
        return item;
      }
      return { ...item, coverToken: merged.coverToken, coverPending: merged.coverPending };
    });
    this.history = normalized;
    this.historyLoaded = true;
    const nextPreviews: Record<number, MangaPreviewSeed> = { ...this.mangaPreviewById };
    for (const item of normalized) {
      this.syncCoverPending(item.mangaId, item.coverPending, item.coverToken);
      nextPreviews[item.mangaId] = {
        id: item.mangaId,
        title: item.title,
        coverToken: item.coverToken,
        coverPending: item.coverPending,
        site: item.site,
        isCompleted: item.isCompleted,
        unreadCount: item.unreadCount,
        bookmarked: item.bookmarked,
      };
    }
    this.mangaPreviewById = nextPreviews;
    coverCache.prefetchTokens(
      normalized.map((item) => ({ id: item.mangaId, token: item.coverToken }))
    );
  }

  setSources(filter: VisibilityFilter, items: SavedSourceView[]) {
    this.sourcesByScope = { ...this.sourcesByScope, [filter]: items };
    if (!this.sourcesLoaded[filter]) {
      this.sourcesLoaded = { ...this.sourcesLoaded, [filter]: true };
    }
    coverCache.prefetchTokens(
      items.map((src) => ({ id: -100000 - src.id, token: src.iconToken }))
    );
  }

  invalidateSources() {
    this.sourcesLoaded = {};
  }

  setMangaPreview(seed: MangaPreviewSeed) {
    const merged = this.mergeLiveCover(seed.id, seed.coverToken, seed.coverPending);
    const normalized: MangaPreviewSeed =
      merged.coverToken === seed.coverToken && merged.coverPending === Boolean(seed.coverPending)
        ? seed
        : { ...seed, coverToken: merged.coverToken, coverPending: merged.coverPending };
    this.syncCoverPending(normalized.id, normalized.coverPending, normalized.coverToken);
    this.mangaPreviewById = { ...this.mangaPreviewById, [normalized.id]: normalized };
  }

  setMangaDetail(detail: MangaView) {
    const merged = this.mergeLiveCover(detail.id, detail.coverToken, detail.coverPending);
    const normalized: MangaView =
      merged.coverToken === detail.coverToken && merged.coverPending === Boolean(detail.coverPending)
        ? detail
        : { ...detail, coverToken: merged.coverToken, coverPending: merged.coverPending };
    this.syncCoverPending(normalized.id, normalized.coverPending, normalized.coverToken);
    const next: Record<number, MangaView> = { ...this.mangaDetailById, [normalized.id]: normalized };
    this.mangaDetailOrder = [
      ...this.mangaDetailOrder.filter((k) => k !== normalized.id),
      normalized.id,
    ];
    while (this.mangaDetailOrder.length > MAX_MANGA_DETAIL_CACHE) {
      const oldest = this.mangaDetailOrder.shift();
      if (oldest !== undefined) {
        delete next[oldest];
      }
    }
    this.mangaDetailById = next;
    this.mangaPreviewById = {
      ...this.mangaPreviewById,
      [normalized.id]: {
        id: normalized.id,
        title: normalized.title,
        coverToken: normalized.coverToken,
        coverPending: normalized.coverPending,
        site: normalized.site,
        isCompleted: normalized.isCompleted,
        unreadCount: normalized.unreadCount,
        bookmarked: normalized.bookmarked,
        hidden: normalized.hidden,
      },
    };
  }

  getMangaDetail(id: number): MangaView | null {
    return this.mangaDetailById[id] ?? null;
  }

  getMangaPreview(id: number): MangaPreviewSeed | null {
    const direct = this.mangaPreviewById[id];
    if (direct) return direct;
    const fromDetail = this.mangaDetailById[id];
    if (fromDetail) {
      return {
        id: fromDetail.id,
        title: fromDetail.title,
        coverToken: fromDetail.coverToken,
        site: fromDetail.site,
        isCompleted: fromDetail.isCompleted,
        unreadCount: fromDetail.unreadCount,
        bookmarked: fromDetail.bookmarked,
        hidden: fromDetail.hidden,
      };
    }
    const fromHistory = this.history.find((h) => h.mangaId === id);
    if (fromHistory) {
      return {
        id: fromHistory.mangaId,
        title: fromHistory.title,
        coverToken: fromHistory.coverToken,
        site: fromHistory.site,
        isCompleted: fromHistory.isCompleted,
        unreadCount: fromHistory.unreadCount,
        bookmarked: fromHistory.bookmarked,
      };
    }
    for (const list of Object.values(this.bookmarksBySort)) {
      const found = list?.find((b) => b.mangaId === id);
      if (found) {
        return {
          id: found.mangaId,
          title: found.title,
          coverToken: found.coverToken,
          site: found.site,
          isCompleted: found.isCompleted,
          unreadCount: found.unreadCount,
          bookmarked: true,
        };
      }
    }
    return null;
  }

  removeMangaDetail(id: number) {
    if (this.mangaDetailById[id]) {
      const next = { ...this.mangaDetailById };
      delete next[id];
      this.mangaDetailById = next;
      this.mangaDetailOrder = this.mangaDetailOrder.filter((k) => k !== id);
    }
    if (this.mangaPreviewById[id]) {
      const nextPrev = { ...this.mangaPreviewById };
      delete nextPrev[id];
      this.mangaPreviewById = nextPrev;
    }
  }

  removeMangaEverywhere(id: number) {
    this.clearCoverPendingState(id);
    this.resolvedCoversById.delete(id);
    this.removeMangaDetail(id);
    if (this.mangaMetaById[id]) {
      const nextMeta = { ...this.mangaMetaById };
      delete nextMeta[id];
      this.mangaMetaById = nextMeta;
    }
    this.removeHistoryItem(id);
    this.removeBookmarkItem(id);
  }

  invalidateBookmarks() {
    this.bookmarksLoaded = {};
  }

  invalidate() {
    for (const timer of this.coverPendingTimers.values()) {
      clearTimeout(timer);
    }
    this.coverPendingTimers.clear();
    this.resolvedCoversById.clear();
    this.coverPendingStartedAt = {};
    this.coverPendingTimedOut = {};
    this.historyLoaded = false;
    this.bookmarksLoaded = {};
    this.sourcesLoaded = {};
    this.mangaMetaById = {};
    this.mangaPreviewById = {};
    this.mangaDetailById = {};
    this.mangaDetailOrder = [];
    coverCache.clear();
  }

  setMangaMetaBatch(entries: readonly CachedMangaMeta[]) {
    if (entries.length === 0) return;
    const next: Record<number, CachedMangaMeta> = { ...this.mangaMetaById };
    for (const meta of entries) {
      next[meta.id] = meta;
    }
    const keys = Object.keys(next);
    if (keys.length > MAX_META_CACHE_ENTRIES) {
      const overflow = keys.length - MAX_META_CACHE_ENTRIES;
      for (let i = 0; i < overflow; i += 1) {
        delete next[Number(keys[i])];
      }
    }
    this.mangaMetaById = next;
  }

  removeHistoryItem(mangaId: number) {
    this.history = this.history.filter((i) => i.mangaId !== mangaId);
  }

  clearHistory() {
    this.history = [];
    this.historyLoaded = true;
  }

  setBookmarks(sort: BookmarkSort, items: BookmarkItemView[]) {
    const normalized = items.map((item) => {
      const merged = this.mergeLiveCover(item.mangaId, item.coverToken, item.coverPending);
      if (merged.coverToken === item.coverToken && merged.coverPending === Boolean(item.coverPending)) {
        return item;
      }
      return { ...item, coverToken: merged.coverToken, coverPending: merged.coverPending };
    });
    this.bookmarksBySort = { ...this.bookmarksBySort, [sort]: normalized };
    if (!this.bookmarksLoaded[sort]) {
      this.bookmarksLoaded = { ...this.bookmarksLoaded, [sort]: true };
    }
    const nextPreviews: Record<number, MangaPreviewSeed> = { ...this.mangaPreviewById };
    for (const item of normalized) {
      this.syncCoverPending(item.mangaId, item.coverPending, item.coverToken);
      if (!nextPreviews[item.mangaId]) {
        nextPreviews[item.mangaId] = {
          id: item.mangaId,
          title: item.title,
          coverToken: item.coverToken,
          coverPending: item.coverPending,
          site: item.site,
          isCompleted: item.isCompleted,
          unreadCount: item.unreadCount,
          bookmarked: true,
        };
      }
    }
    this.mangaPreviewById = nextPreviews;
    coverCache.prefetchTokens(
      normalized.map((item) => ({ id: item.mangaId, token: item.coverToken }))
    );
  }

  removeBookmarkItem(mangaId: number) {
    const next: Partial<Record<BookmarkSort, BookmarkItemView[]>> = {};
    for (const [k, list] of Object.entries(this.bookmarksBySort)) {
      if (list) {
        next[k as BookmarkSort] = list.filter((i) => i.mangaId !== mangaId);
      }
    }
    this.bookmarksBySort = next;
  }

  updateMangaCover(mangaId: number, coverToken: string | null, pending = false) {
    if (mangaId > 0 && coverToken) {
      this.resolvedCoversById.set(mangaId, coverToken);
    }
    this.syncCoverPending(mangaId, pending, coverToken);
    const applyToken = (current: string | null): string | null =>
      coverToken !== null ? coverToken : current;
    const nextPending = Boolean(pending && !coverToken);
    this.history = this.history.map((item) =>
      item.mangaId === mangaId
        ? { ...item, coverToken: applyToken(item.coverToken), coverPending: nextPending }
        : item
    );
    const next: Partial<Record<BookmarkSort, BookmarkItemView[]>> = {};
    for (const [k, list] of Object.entries(this.bookmarksBySort)) {
      if (list) {
        next[k as BookmarkSort] = list.map((item) =>
          item.mangaId === mangaId
            ? { ...item, coverToken: applyToken(item.coverToken), coverPending: nextPending }
            : item
        );
      }
    }
    this.bookmarksBySort = next;
    if (this.mangaPreviewById[mangaId]) {
      const cur = this.mangaPreviewById[mangaId];
      this.mangaPreviewById = {
        ...this.mangaPreviewById,
        [mangaId]: {
          ...cur,
          coverToken: applyToken(cur.coverToken),
          coverPending: nextPending,
        },
      };
    }
    if (this.mangaDetailById[mangaId]) {
      const cur = this.mangaDetailById[mangaId];
      this.mangaDetailById = {
        ...this.mangaDetailById,
        [mangaId]: {
          ...cur,
          coverToken: applyToken(cur.coverToken),
          coverPending: nextPending,
        },
      };
    }
  }
}

export const libraryCache = new LibraryCacheStore();
