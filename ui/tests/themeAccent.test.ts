import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_NAV_ORDER,
  moveNavDestination,
  normalizeNavOrder,
} from "../src/lib/themeAccent.ts";

test("normalizeNavOrder deduplicates and preserves all five primary destinations", () => {
  assert.deepEqual(normalizeNavOrder(undefined), [...DEFAULT_NAV_ORDER]);
  assert.deepEqual(
    normalizeNavOrder(["settings", "home", "home"]),
    ["settings", "home", "sources", "bookmarks", "history"]
  );
  assert.deepEqual(
    normalizeNavOrder(["bookmarks", "unknown" as never, "history"]),
    ["bookmarks", "history", "home", "sources", "settings"]
  );
});

test("moveNavDestination reorders within bounds without duplicates or drops", () => {
  const step1 = moveNavDestination(DEFAULT_NAV_ORDER, 4, -1);
  assert.deepEqual(step1, ["home", "sources", "bookmarks", "settings", "history"]);

  const boundaryUp = moveNavDestination(step1, 0, -1);
  assert.deepEqual(boundaryUp, step1);

  const boundaryDown = moveNavDestination(step1, 4, 1);
  assert.deepEqual(boundaryDown, step1);

  const step2 = moveNavDestination(step1, 0, 1);
  assert.deepEqual(step2, ["sources", "home", "bookmarks", "settings", "history"]);
});
