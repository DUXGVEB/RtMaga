import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";

const UI_ROOT = resolve(import.meta.dirname, "..");

test("RandomMangaModal genre dropdown stacks cleanly above isolated StackDeck", () => {
  const modal = readFileSync(
    resolve(UI_ROOT, "src/lib/components/RandomMangaModal.svelte"),
    "utf8"
  );
  const deck = readFileSync(resolve(UI_ROOT, "src/lib/components/StackDeck.svelte"), "utf8");

  assert.match(modal, /<div class="relative z-40">[\s\S]*?aria-expanded=\{genreMenuOpen\}/);
  assert.match(modal, /<div class="relative z-0 mt-3 -mx-4">[\s\S]*?<StackDeck/);
  assert.match(deck, /class="deck-stage isolate z-0 relative/);
});

test("WebFilterBar uses card-surface blur glass instead of solid opaque inline surface", () => {
  const bar = readFileSync(resolve(UI_ROOT, "src/lib/components/WebFilterBar.svelte"), "utf8");
  const sectionOpen = bar.match(/<section[\s\S]*?>/);
  assert.ok(sectionOpen, "expected <section> root in WebFilterBar");
  assert.match(sectionOpen[0], /\bcard-surface\b/);
  assert.doesNotMatch(sectionOpen[0], /background-color\s*:\s*var\(--surface\)/);
});

test("SortBar hides date direction when sorting by title and drops trailing truoc in Vietnamese labels", () => {
  const i18n = readFileSync(resolve(UI_ROOT, "src/lib/i18n.ts"), "utf8");
  assert.match(i18n, /newestFirst:\s*"Mới nhất",/);
  assert.match(i18n, /oldestFirst:\s*"Cũ nhất",/);
  assert.doesNotMatch(i18n, /Mới nhất trước|Cũ nhất trước/);

  for (const page of ["pages/Home.svelte", "pages/Bookmarks.svelte", "pages/Sources.svelte"]) {
    const src = readFileSync(resolve(UI_ROOT, "src", page), "utf8");
    assert.match(
      src,
      /direction=\{sortField === "title" \? undefined : sortDir\}/,
      `${page} must hide direction when sorting by title`
    );
    assert.doesNotMatch(
      src,
      /localeCompare\([^\n]*\)\s*\*\s*dir/,
      `${page} must sort titles A-Z without applying date desc multiplier`
    );
  }
});

test("HeroTransition handoff avoids 240ms opacity transition flicker and marks History covers decoded", () => {
  const manga = readFileSync(resolve(UI_ROOT, "src/pages/Manga.svelte"), "utf8");
  const history = readFileSync(resolve(UI_ROOT, "src/pages/History.svelte"), "utf8");
  const heroLayer = readFileSync(
    resolve(UI_ROOT, "src/lib/components/HeroTransitionLayer.svelte"),
    "utf8"
  );

  assert.doesNotMatch(
    manga,
    /data-hero-cover-target="manga-\{effectiveId\}"[\s\S]{0,400}opacity:\s*\{heroTargetHidden/
  );
  assert.match(
    manga,
    /data-hero-cover-target="manga-\{effectiveId\}"[\s\S]{0,400}visibility:\s*\{heroTargetHidden\s*\?\s*'hidden'\s*:\s*'visible'\}/
  );
  assert.match(history, /coverCache\.markDecoded\(item\.mangaId,\s*item\.coverToken\)/);
  assert.doesNotMatch(
    heroLayer,
    /node\.style\.willChange\s*=\s*"";\s*\n\s*finishWithHandoff\(/
  );
});
