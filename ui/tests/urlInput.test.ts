import assert from "node:assert/strict";
import test from "node:test";
import {
  classifyUrlInput,
  extractSharedUrl,
  isLikelyDirectContentUrl,
  isLikelyDirectLink,
} from "../src/lib/urlInput.ts";

test("classifyUrlInput accepts ports, query/hash bare domains, protocol-relative, wrapped, punycode, and IDN links", () => {
  const cases: ReadonlyArray<readonly [string, string]> = [
    ["site.example:8443/manga/sky-blade", "site.example:8443/manga/sky-blade"],
    ["site.example?s=hero", "site.example?s=hero"],
    ["site.example#/manga/sky-blade", "site.example#/manga/sky-blade"],
    ["//site.example/manga/sky-blade", "//site.example/manga/sky-blade"],
    ["<https://site.example/manga/sky-blade>", "https://site.example/manga/sky-blade"],
    ['"https://site.example/manga/sky-blade"', "https://site.example/manga/sky-blade"],
    ["site.example.test/manga/sky-blade", "site.example.test/manga/sky-blade"],
    ["truyện.example.vn/truyen/anh-hung", "truyện.example.vn/truyen/anh-hung"],
    ["\u200Bhttps://site.example/manga/sky-blade\uFEFF", "https://site.example/manga/sky-blade"],
    ["rtmaga://manga?url=https://site.example/manga/1", "rtmaga://manga?url=https://site.example/manga/1"],
  ];

  for (const [raw, expectedUrl] of cases) {
    const got = classifyUrlInput(raw);
    assert.deepEqual(got, { kind: "direct_link", url: expectedUrl }, `input ${raw}`);
    assert.equal(isLikelyDirectLink(raw), true, `isLikelyDirectLink(${raw})`);
  }
});

test("extractSharedUrl and classifyUrlInput extract URLs from Android share-sheet text", () => {
  const prose = "Read Sky Blade Chapter 5 at https://reader.example/manga/sky-blade/ch-5.";
  assert.equal(extractSharedUrl(prose), "https://reader.example/manga/sky-blade/ch-5");
  assert.deepEqual(classifyUrlInput(prose), {
    kind: "direct_link",
    url: "https://reader.example/manga/sky-blade/ch-5",
  });

  const wrappedInParens = "Sky Blade (https://reader.example/manga/sky-blade), check it out!";
  assert.equal(extractSharedUrl(wrappedInParens), "https://reader.example/manga/sky-blade");

  const multiline = "Sky Blade\nhttps://reader.example/manga/sky-blade?page=2\nRecommended";
  assert.deepEqual(classifyUrlInput(multiline), {
    kind: "direct_link",
    url: "https://reader.example/manga/sky-blade?page=2",
  });
});

test("classifyUrlInput flags typoed or unsupported schemes as malformed_url instead of keyword search", () => {
  for (const raw of [
    "htps://site.example/manga/1",
    "https//site.example/manga/1",
    "https:/site.example/manga/1",
    "ftp://site.example/manga/1",
  ]) {
    assert.deepEqual(classifyUrlInput(raw), { kind: "malformed_url", raw }, `input ${raw}`);
  }
});

test("classifyUrlInput keeps normal search queries as keyword", () => {
  for (const query of ["Sky Blade", "solo adventure", "truyện hành động", "manga"]) {
    assert.deepEqual(classifyUrlInput(query), { kind: "keyword", query }, `input ${query}`);
  }
});

test("isLikelyDirectContentUrl distinguishes series/chapter URLs from home/catalog/search URLs", () => {
  assert.equal(isLikelyDirectContentUrl("https://site.example/manga/sky-blade"), true);
  assert.equal(isLikelyDirectContentUrl("https://site.example/manga/sky-blade/chapter-5"), true);
  assert.equal(isLikelyDirectContentUrl("https://site.example/#/manga/sky-blade"), true);
  assert.equal(isLikelyDirectContentUrl("rtmaga://manga?url=https://site.example/m/1"), true);

  assert.equal(isLikelyDirectContentUrl("https://site.example/"), false);
  assert.equal(isLikelyDirectContentUrl("site.example"), false);
  assert.equal(isLikelyDirectContentUrl("https://site.example/browse"), false);
  assert.equal(isLikelyDirectContentUrl("https://site.example/ranking/weekly"), false);
  assert.equal(isLikelyDirectContentUrl("https://site.example/genres/action"), false);
  assert.equal(isLikelyDirectContentUrl("https://site.example/?s=sky"), false);
  assert.equal(isLikelyDirectContentUrl("https://site.example/author/creator-a"), false);
});
