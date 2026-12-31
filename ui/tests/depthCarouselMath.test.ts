import assert from "node:assert/strict";
import test from "node:test";
import {
  deriveSlug,
  extractGenreStats,
  filterItemsByGenre,
  RANDOM_POOL_MAX_BOUND,
  sampleBoundedPool,
  type RandomMangaItem,
} from "../src/lib/depthCarouselMath.ts";

function makeItem(id: number, genres: string[] = []): RandomMangaItem {
  return {
    id,
    title: `Manga ${id}`,
    cover: `tok_${id}`,
    genres,
    chapters: id * 10,
    rating: "50%",
    status: "ongoing",
    summary: `Summary for ${id}`,
    slug: `manga-${id}`,
    site: "example.com",
    bookmarked: id % 2 === 0,
    hasNew: false,
    isCompleted: false,
    unreadCount: 2,
    latestChapterName: `Ch. ${id * 10}`,
    resumeChapterUrl: `https://example.com/m/${id}/c1`,
    resumeScrollRatio: 0,
    resumePageIndex: 0,
    metadataLoaded: true,
  };
}

test("sampleBoundedPool enforces 24..32 RAM bound, deduplicates IDs, and avoids initial repeat", () => {
  const large = Array.from({ length: 120 }, (_, i) => makeItem(i + 1));
  large.push(makeItem(1), makeItem(2));

  const pool = sampleBoundedPool(large, 28, 1, () => 0.0);
  assert.equal(pool.length, 28);
  assert.ok(pool.length <= RANDOM_POOL_MAX_BOUND);
  assert.equal(new Set(pool.map((x) => x.id)).size, 28);
  assert.notEqual(pool[0].id, 1);

  const clamped = sampleBoundedPool(large, 999, null, () => 0.3);
  assert.equal(clamped.length, RANDOM_POOL_MAX_BOUND);
});

test("genre extraction, filtering, and slug derivation work cleanly", () => {
  const items = [
    makeItem(1, ["Action", "Fantasy"]),
    makeItem(2, ["action", "Comedy"]),
    makeItem(3, ["Fantasy", "Romance"]),
  ];

  const stats = extractGenreStats(items);
  assert.equal(stats[0].count, 2);
  assert.equal(stats[1].count, 2);

  const filtered = filterItemsByGenre(items, "ACTION");
  assert.deepEqual(
    filtered.map((x) => x.id),
    [1, 2]
  );

  const messyItems = [
    makeItem(10, ["  Slice   of   Life  ", "  Action\tAdventure "]),
    makeItem(11, ["Drama"]),
  ];
  const messyStats = extractGenreStats(messyItems);
  const solStat = messyStats.find((s) => s.name === "Slice of Life");
  assert.ok(solStat, "expected sanitized Slice of Life genre");
  assert.deepEqual(
    filterItemsByGenre(messyItems, solStat.name).map((x) => x.id),
    [10]
  );

  assert.equal(deriveSlug("https://example.com/manga/one-piece/", "One Piece"), "one-piece");
  assert.equal(deriveSlug("", "Solo Leveling!"), "solo-leveling");
});
