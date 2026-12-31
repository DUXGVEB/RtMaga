import { sanitizeTagLabel } from "./tagSanitizer.ts";
import type { BookmarkItemView, HistoryItemView, MangaView } from "./types";

function isCatalogOnlyEntry(site: string, chapterUrl: string | null | undefined): boolean {
  if (site === "local:tachibk") return true;
  return Boolean(chapterUrl && chapterUrl.startsWith("https://tachibk.local/"));
}

export const RANDOM_POOL_MIN_BOUND = 24;
export const RANDOM_POOL_DEFAULT_BOUND = 28;
export const RANDOM_POOL_MAX_BOUND = 32;

export interface CachedMangaMeta {
  id: number;
  genres: string[];
  tags: string[];
  status: string | null;
  summary: string | null;
  totalChapters: number;
  canonicalUrl: string | null;
}

export interface RandomMangaItem {
  id: number;
  title: string;
  cover: string | null;
  genres: string[];
  chapters: number;
  rating: string | null;
  status: string | null;
  summary: string | null;
  slug: string;
  site: string;
  bookmarked: boolean;
  hasNew: boolean;
  isCompleted: boolean;
  unreadCount: number;
  latestChapterName: string | null;
  resumeChapterUrl: string | null;
  resumeScrollRatio: number;
  resumePageIndex: number;
  metadataLoaded: boolean;
}

export interface GenreStat {
  name: string;
  count: number;
}

export function deriveSlug(url: string | null | undefined, title: string): string {
  const rawUrl = (url ?? "").trim();
  if (rawUrl) {
    try {
      const parsed = new URL(rawUrl);
      const segments = parsed.pathname.split("/").filter(Boolean);
      const last = segments[segments.length - 1];
      if (last) {
        return decodeURIComponent(last).slice(0, 64);
      }
    } catch {
      const cleaned = rawUrl.replace(/[?#].*$/, "").replace(/\/+$/, "");
      const last = cleaned.split("/").filter(Boolean).pop();
      if (last) return last.slice(0, 64);
    }
  }
  return title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 64);
}

export function extractCachedMangaMeta(view: MangaView): CachedMangaMeta {
  const cleanGenres = dedupeLabels(view.genres);
  const cleanTags = dedupeLabels(view.tags);
  return {
    id: view.id,
    genres: cleanGenres,
    tags: cleanTags,
    status: view.status?.trim() || null,
    summary: view.description?.trim() || null,
    totalChapters: view.chapters.length,
    canonicalUrl: view.canonicalUrl ?? view.url ?? null,
  };
}

function dedupeLabels(values: readonly string[] | undefined): string[] {
  if (!values || values.length === 0) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of values) {
    const clean = raw.trim();
    if (!clean) continue;
    const key = clean.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      out.push(clean);
    }
  }
  return out;
}

function deriveRatingCue(
  totalChapters: number,
  unreadCount: number,
  isCompleted: boolean
): string | null {
  if (isCompleted) return "100%";
  if (totalChapters > 0 && unreadCount >= 0 && unreadCount < totalChapters) {
    const read = Math.max(0, totalChapters - unreadCount);
    const pct = Math.round((read / totalChapters) * 100);
    if (pct > 0) return `${pct}%`;
  }
  return null;
}

export function mapHistoryToRandomItem(
  item: HistoryItemView,
  meta?: CachedMangaMeta
): RandomMangaItem {
  const genres = meta ? (meta.genres.length > 0 ? meta.genres : meta.tags) : [];
  const chapters = Math.max(item.totalChapters, meta?.totalChapters ?? 0);
  const canResume = Boolean(item.chapterUrl) && !isCatalogOnlyEntry(item.site, item.chapterUrl);
  return {
    id: item.mangaId,
    title: item.title,
    cover: item.coverToken,
    genres,
    chapters,
    rating: deriveRatingCue(chapters, item.unreadCount, item.isCompleted),
    status: meta?.status ?? null,
    summary: meta?.summary ?? null,
    slug: deriveSlug(meta?.canonicalUrl ?? item.mangaUrl, item.title),
    site: item.site,
    bookmarked: item.bookmarked,
    hasNew: item.hasNew,
    isCompleted: item.isCompleted,
    unreadCount: item.unreadCount,
    latestChapterName: item.latestChapterName ?? item.chapterName ?? null,
    resumeChapterUrl: canResume ? item.chapterUrl : null,
    resumeScrollRatio: item.scrollRatio,
    resumePageIndex: item.pageIndex,
    metadataLoaded: Boolean(meta),
  };
}

export function mapBookmarkToRandomItem(
  item: BookmarkItemView,
  meta?: CachedMangaMeta
): RandomMangaItem {
  const genres = meta ? (meta.genres.length > 0 ? meta.genres : meta.tags) : [];
  const chapters = Math.max(item.totalChapters, meta?.totalChapters ?? 0);
  const canResume = Boolean(item.chapterUrl) && !isCatalogOnlyEntry(item.site, item.chapterUrl);
  return {
    id: item.mangaId,
    title: item.title,
    cover: item.coverToken,
    genres,
    chapters,
    rating: deriveRatingCue(chapters, item.unreadCount, item.isCompleted),
    status: meta?.status ?? null,
    summary: meta?.summary ?? null,
    slug: deriveSlug(meta?.canonicalUrl ?? item.mangaUrl, item.title),
    site: item.site,
    bookmarked: true,
    hasNew: item.hasNew,
    isCompleted: item.isCompleted,
    unreadCount: item.unreadCount,
    latestChapterName: item.latestChapterName ?? item.chapterName ?? null,
    resumeChapterUrl: canResume ? item.chapterUrl : null,
    resumeScrollRatio: item.scrollRatio ?? 0,
    resumePageIndex: item.pageIndex ?? 0,
    metadataLoaded: Boolean(meta),
  };
}

export function buildUnifiedLibraryItems(
  history: readonly HistoryItemView[],
  bookmarks: readonly BookmarkItemView[],
  metaById: Readonly<Record<number, CachedMangaMeta>>,
  scope: "all" | "bookmarks" = "all"
): RandomMangaItem[] {
  const byId = new Map<number, RandomMangaItem>();
  if (scope === "all") {
    for (const h of history) {
      byId.set(h.mangaId, mapHistoryToRandomItem(h, metaById[h.mangaId]));
    }
  }
  for (const b of bookmarks) {
    const existing = byId.get(b.mangaId);
    if (existing) {
      existing.bookmarked = true;
      if (!existing.cover && b.coverToken) existing.cover = b.coverToken;
      if (b.totalChapters > existing.chapters) existing.chapters = b.totalChapters;
    } else {
      byId.set(b.mangaId, mapBookmarkToRandomItem(b, metaById[b.mangaId]));
    }
  }
  return Array.from(byId.values());
}

export function extractGenreStats(items: readonly RandomMangaItem[]): GenreStat[] {
  const counts = new Map<string, { name: string; count: number }>();
  for (const item of items) {
    const seenInItem = new Set<string>();
    for (const raw of item.genres) {
      const clean = sanitizeTagLabel(raw, item.site);
      if (!clean) continue;
      const key = clean.toLowerCase();
      if (seenInItem.has(key)) continue;
      seenInItem.add(key);
      const entry = counts.get(key);
      if (entry) {
        entry.count += 1;
      } else {
        counts.set(key, { name: clean, count: 1 });
      }
    }
  }
  return Array.from(counts.values()).sort(
    (a, b) => b.count - a.count || a.name.localeCompare(b.name)
  );
}

export function filterItemsByGenre(
  items: readonly RandomMangaItem[],
  genre: string | null
): RandomMangaItem[] {
  if (!genre || genre === "__all__") return [...items];
  const target = (sanitizeTagLabel(genre) || genre.trim()).toLowerCase();
  if (!target) return [...items];
  return items.filter((item) =>
    item.genres.some((g) => {
      const clean = sanitizeTagLabel(g, item.site);
      return clean !== null && clean.toLowerCase() === target;
    })
  );
}

export function sampleBoundedPool<T extends { id: number }>(
  items: readonly T[],
  maxSize: number = RANDOM_POOL_DEFAULT_BOUND,
  avoidInitialId: number | null = null,
  rng: () => number = Math.random
): T[] {
  const limit = Math.max(RANDOM_POOL_MIN_BOUND, Math.min(RANDOM_POOL_MAX_BOUND, maxSize));
  const seen = new Set<number>();
  const unique: T[] = [];
  for (const item of items) {
    if (!seen.has(item.id)) {
      seen.add(item.id);
      unique.push(item);
    }
  }
  const n = unique.length;
  if (n === 0) return [];

  const take = Math.min(n, limit);
  const pool = [...unique];
  for (let i = 0; i < take; i += 1) {
    const j = i + Math.floor(rng() * (n - i));
    const tmp = pool[i];
    pool[i] = pool[j];
    pool[j] = tmp;
  }
  const bounded = pool.slice(0, take);

  if (avoidInitialId !== null && bounded.length > 1 && bounded[0].id === avoidInitialId) {
    const swapIdx = 1 + Math.floor(rng() * (bounded.length - 1));
    const tmp = bounded[0];
    bounded[0] = bounded[swapIdx];
    bounded[swapIdx] = tmp;
  }

  return bounded;
}
