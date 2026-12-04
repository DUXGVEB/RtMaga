import assert from "node:assert/strict";
import test from "node:test";
import {
  isChapterCancellation,
  isStaleChapterLoad,
  shouldIgnoreChapterLoadFailure,
} from "../src/lib/chapterLoadRace.ts";

const nextTick = () => new Promise<void>((resolve) => setTimeout(resolve, 5));

async function simulateChapterLoad(
  generation: number,
  currentGeneration: () => number,
  outcome: Promise<string>,
  onError: (err: unknown) => void,
): Promise<string | null> {
  try {
    const result = await outcome;
    if (isStaleChapterLoad(generation, currentGeneration())) return null;
    return result;
  } catch (err) {
    if (shouldIgnoreChapterLoadFailure(err, generation, currentGeneration())) return null;
    onError(err);
    return null;
  }
}

test("structured and AbortError cancellations are recognized, but genuine failures are not", () => {
  assert.equal(isChapterCancellation({ kind: "cancelled", code: "cancelled" }), true);
  assert.equal(isChapterCancellation({ kind: "Cancelled" }), true);
  assert.equal(isChapterCancellation({ code: "CANCELLED" }), true);
  assert.equal(isChapterCancellation({ code: "REQUEST_CANCELLED" }), true);
  assert.equal(isChapterCancellation({ code: "cancelled" }), true);
  assert.equal(isChapterCancellation(JSON.stringify({ kind: "cancelled" })), true);
  assert.equal(isChapterCancellation(new DOMException("aborted", "AbortError")), true);
  assert.equal(isChapterCancellation({ kind: "network", message: "offline" }), false);
  assert.equal(isChapterCancellation({ kind: "internal", message: "cancelled" }), false);
  assert.equal(isChapterCancellation("cancelled"), false);
});

test("cancelled rejection never reaches the Reader error state", async () => {
  const errors: unknown[] = [];
  const result = await simulateChapterLoad(
    1,
    () => 1,
    Promise.reject({ kind: "cancelled", code: "cancelled" }),
    (err) => errors.push(err),
  );
  assert.equal(result, null);
  assert.deepEqual(errors, [], "cancellation must not produce an error screen");
});

test("rapid chapter switching discards stale resolutions and stale rejections", async () => {
  const errors: unknown[] = [];
  let current = 1;
  const slow = nextTick().then(() => "chapter-1");
  const fast = Promise.resolve("chapter-2");

  const stale = simulateChapterLoad(1, () => current, slow, (err) => errors.push(err));
  current = 2;
  const fresh = simulateChapterLoad(2, () => current, fast, (err) => errors.push(err));

  assert.equal(await fresh, "chapter-2");
  assert.equal(await stale, null, "superseded chapter resolution must be ignored");
  assert.deepEqual(errors, []);

  const staleFailure = simulateChapterLoad(
    1,
    () => current,
    Promise.reject({ kind: "network", message: "offline" }),
    (err) => errors.push(err),
  );
  assert.equal(await staleFailure, null, "stale generation must suppress even genuine errors");
  assert.deepEqual(errors, []);
});

test("current-generation genuine failures still surface", async () => {
  const errors: unknown[] = [];
  const genuine = { kind: "network", message: "offline" };
  await simulateChapterLoad(3, () => 3, Promise.reject(genuine), (err) => errors.push(err));
  assert.deepEqual(errors, [genuine], "network errors must never be suppressed");
});
