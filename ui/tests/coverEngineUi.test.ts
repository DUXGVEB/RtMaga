import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  COVER_PENDING_TIMEOUT_MS,
  COVER_ZOOM_MAT_PX,
  computeZoomImageConstraints,
  computeZoomStageMaxWidthPx,
  isCoverPendingActive,
  remainingCoverPendingMs,
} from "../src/lib/coverPending.ts";

const uiRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");

test("pending cover loader caps at 15s and reports exact remaining window", () => {
  assert.equal(COVER_PENDING_TIMEOUT_MS, 15_000);
  assert.equal(isCoverPendingActive(undefined, 1000), false);
  assert.equal(isCoverPendingActive(1000, 1000), true);
  assert.equal(isCoverPendingActive(1000, 15_999), true);
  assert.equal(isCoverPendingActive(1000, 16_000), false);
  assert.equal(remainingCoverPendingMs(1000, 6000), 10_000);
  assert.equal(remainingCoverPendingMs(1000, 25_000), 0);
});

test("CoverZoomModal constraints never enlarge beyond naturalWidth and reject invalid sizes", () => {
  assert.equal(computeZoomImageConstraints(0, 400), null);
  assert.equal(computeZoomImageConstraints(300, -1), null);
  assert.equal(computeZoomImageConstraints(Number.NaN, 400), null);

  const small = computeZoomImageConstraints(260, 390);
  assert.deepEqual(small, {
    maxWidthPx: 260,
    maxHeightPx: 390,
    aspectRatio: 260 / 390,
  });
});

test("UI components render solid black LatticeLoader pending states and single-request blurred zoom", () => {
  const gridCard = fs.readFileSync(
    path.join(uiRoot, "lib/components/MangaGridCard.svelte"),
    "utf8"
  );
  assert.match(gridCard, /background-color:\s*#000000/, "grid card uses solid black when pending");
  assert.match(gridCard, /<LatticeLoader\s+size="sm"/, "grid card uses sm LatticeLoader");

  const detailPage = fs.readFileSync(path.join(uiRoot, "pages/Manga.svelte"), "utf8");
  assert.match(detailPage, /background-color:\s*#000000/, "detail cover uses solid black when pending");
  assert.match(detailPage, /<LatticeLoader\s+size="md"/, "detail cover uses md LatticeLoader");

  const zoomModal = fs.readFileSync(
    path.join(uiRoot, "lib/components/CoverZoomModal.svelte"),
    "utf8"
  );
  assert.match(zoomModal, /<LatticeLoader\s+size="md"/, "zoom modal uses md LatticeLoader");
  assert.match(
    zoomModal,
    /max-width:\s*min\(100%,\s*\$\{naturalWidth\}px\)/,
    "zoom modal never displays image wider than naturalWidth"
  );
  assert.match(zoomModal, /<canvas/, "zoom modal renders blurred backdrop via canvas without extra request");
  assert.doesNotMatch(zoomModal, /thumbSrc/, "zoom modal issues only one cover image request");

  const libraryCacheTs = fs.readFileSync(
    path.join(uiRoot, "lib/stores/libraryCache.svelte.ts"),
    "utf8"
  );
  assert.match(libraryCacheTs, /COVER_PENDING_TIMEOUT_MS/, "store enforces 15s pending timeout");
  assert.match(
    libraryCacheTs,
    /updateMangaCover\(mangaId:\s*number,\s*coverToken:\s*string\s*\|\s*null/,
    "late cover update replaces placeholder"
  );

  const browsePage = fs.readFileSync(path.join(uiRoot, "pages/Browse.svelte"), "utf8");
  assert.doesNotMatch(browsePage, /anilist/i, "Browse page never calls AniList");
});

test("Manga.svelte cover sync effect never reassigns lockedCoverToken unconditionally", () => {
  const mangaPage = fs.readFileSync(path.join(uiRoot, "pages/Manga.svelte"), "utf8");
  assert.doesNotMatch(
    mangaPage,
    /const\s+displayCoverToken\s*=\s*\$derived\.by\([\s\S]{0,220}lockedCoverToken/,
    "displayCoverToken must not create a reactive dependency cycle with lockedCoverToken"
  );
  assert.doesNotMatch(
    mangaPage,
    /if\s*\(alreadyReady\)\s*\{\s*coverLoaded\s*=\s*true;\s*coverSkipFade\s*=\s*true;\s*coverError\s*=\s*false;\s*lockedCoverToken\s*=\s*\{/,
    "alreadyReady branch must not allocate a new lockedCoverToken object unconditionally"
  );
});

test("CoverZoomModal blur canvas avoids conflicting static opacity class and libraryCache preserves live covers", () => {
  const zoomModal = fs.readFileSync(
    path.join(uiRoot, "lib/components/CoverZoomModal.svelte"),
    "utf8"
  );
  assert.doesNotMatch(
    zoomModal,
    /blurCanvasEl[\s\S]{0,260}opacity-80\s+blur-2xl[\s\S]{0,80}\? 'opacity-80'/,
    "blur canvas must not duplicate static opacity-80 alongside dynamic opacity toggle"
  );

  const libraryCacheTs = fs.readFileSync(
    path.join(uiRoot, "lib/stores/libraryCache.svelte.ts"),
    "utf8"
  );
  assert.match(
    libraryCacheTs,
    /resolvedCoversById/,
    "libraryCache must preserve live cover tokens against stale in-flight null responses"
  );
});

test("CoverZoomModal tightens outer stage and rounds inset small covers without upscaling", () => {
  assert.equal(computeZoomStageMaxWidthPx(null), null);
  assert.equal(computeZoomStageMaxWidthPx(0), null);
  assert.equal(computeZoomStageMaxWidthPx(-50), null);
  assert.equal(computeZoomStageMaxWidthPx(Number.NaN), null);
  assert.equal(computeZoomStageMaxWidthPx(262), 262 + COVER_ZOOM_MAT_PX);
  assert.equal(computeZoomStageMaxWidthPx(460), 460 + COVER_ZOOM_MAT_PX);

  const zoomModal = fs.readFileSync(
    path.join(uiRoot, "lib/components/CoverZoomModal.svelte"),
    "utf8"
  );
  assert.match(
    zoomModal,
    /computeZoomStageMaxWidthPx/,
    "CoverZoomModal uses compact stage cap for small covers"
  );
  assert.match(
    zoomModal,
    /rounded-\[14px\]/,
    "CoverZoomModal applies rounded framing to inset small covers"
  );
});
