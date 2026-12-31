import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import {
  canDriveDeck,
  getDeckCardStyle,
  getNextAnchor,
  getSpinTarget,
  pickWinnerIndex,
  wrapIndex,
} from "../src/lib/stackDeckMath.ts";

test("deck with fewer than two items is locked", () => {
  assert.equal(canDriveDeck(0), false);
  assert.equal(canDriveDeck(1), false);
  assert.equal(canDriveDeck(2), true);
});

test("only the active card is sharp and on top", () => {
  for (const size of [2, 3, 9, 28]) {
    const styles = Array.from({ length: size }, (_, index) => getDeckCardStyle(index, 0, size, 0, 150));
    assert.equal(styles[0].blur, 0);
    assert.ok(styles.slice(1).every((style) => style.blur > 0 && style.zIndex < styles[0].zIndex));
  }
});

test("top card changes only when the next one nearly reaches center", () => {
  assert.equal(getNextAnchor(0.9, 0), 0);
  assert.equal(getNextAnchor(0.95, 0), 1);
});

test("spin lands on the winner", () => {
  for (const size of [2, 3, 10, 28]) {
    for (const start of [-2.3, -0.6, 0, 0.4, 7.2, size - 1]) {
      for (let winner = 0; winner < size; winner += Math.max(1, Math.floor(size / 4))) {
        const target = getSpinTarget(start, winner, size);
        assert.equal(Number.isInteger(target), true);
        assert.equal(wrapIndex(target, size), winner);
      }
    }
  }
});

test("recent picks are skipped when the pool allows it", () => {
  assert.equal(pickWinnerIndex([1, 2, 3], [1], () => 0), 1);
  assert.equal(pickWinnerIndex([], [], () => 0), -1);
});

test("RandomMangaModal open effect untracks lastPickedId and pool inputs so spin end stays on winner", () => {
  const modalPath = path.resolve(
    path.dirname(fileURLToPath(import.meta.url)),
    "../src/lib/components/RandomMangaModal.svelte"
  );
  const src = fs.readFileSync(modalPath, "utf8");

  const effectMatch = src.match(/\$effect\.pre\(\(\)\s*=>\s*\{([\s\S]*?)\n\s*\}\);/);
  assert.ok(effectMatch, "expected open $effect.pre in RandomMangaModal.svelte");
  const effectBody = effectMatch[1];
  assert.match(
    effectBody,
    /untrack\s*\([\s\S]*?rebuildPool\s*\(\s*randomMangaStore\.lastPickedId/,
    "open $effect.pre must wrap rebuildPool(randomMangaStore.lastPickedId, ...) in untrack() so rememberPick() at spin end cannot reshuffle poolIds away from winner"
  );

  const ensureMatch = src.match(/async function ensureLibraryLoaded\([^)]*\)\s*\{([\s\S]*?)\n\s*\}/);
  assert.ok(ensureMatch, "expected ensureLibraryLoaded in RandomMangaModal.svelte");
  assert.match(
    ensureMatch[1],
    /!isSpinning[\s\S]*?rebuildPool\s*\(/,
    "ensureLibraryLoaded must not rebuild pool while spinning"
  );
});
