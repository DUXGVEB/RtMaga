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
    ["site.xn--p1ai/manga/sky-blade", "site.xn--p1ai/manga/sky-blade"],
    ["truyện.vn/truyen/anh-hung", "truyện.vn/truyen/anh-hung"],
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

  const leadingWrappedWithProse = "(https://reader.example/manga/sky-blade) check it out";
  assert.equal(extractSharedUrl(leadingWrappedWithProse), "https://reader.example/manga/sky-blade");
  assert.deepEqual(classifyUrlInput(leadingWrappedWithProse), {
    kind: "direct_link",
    url: "https://reader.example/manga/sky-blade",
  });

  const leadingAnglesWithProse = "<https://reader.example/manga/sky-blade> check it out";
  assert.equal(extractSharedUrl(leadingAnglesWithProse), "https://reader.example/manga/sky-blade");
});

test("classifyUrlInput and extractSharedUrl never truncate URLs containing whitespace", () => {
  const cases: ReadonlyArray<readonly [string, string]> = [
    ["https://reader.example/manga/sky blade", "https://reader.example/manga/sky blade"],
    ["http://reader.example/manga/sky blade", "http://reader.example/manga/sky blade"],
    ["rtmaga://manga?title=sky blade", "rtmaga://manga?title=sky blade"],
    ["https://reader.example/manga/sky\nblade", "https://reader.example/manga/sky\nblade"],
    ["<https://reader.example/manga/sky blade>", "https://reader.example/manga/sky blade"],
    ["(https://reader.example/manga/sky blade).", "https://reader.example/manga/sky blade"],
    ["//reader.example/manga/sky blade", "//reader.example/manga/sky blade"],
    ["reader.example/manga/sky blade", "reader.example/manga/sky blade"],
    ["https://", "https://"],
  ];

  for (const [raw, expectedRaw] of cases) {
    assert.equal(extractSharedUrl(raw), null, `extractSharedUrl must not truncate ${raw}`);
    assert.deepEqual(
      classifyUrlInput(raw),
      { kind: "malformed_url", raw: expectedRaw },
      `classifyUrlInput(${raw})`
    );
    assert.equal(isLikelyDirectLink(raw), false, `isLikelyDirectLink(${raw})`);
  }

  assert.equal(
    extractSharedUrl("(https://reader.example/manga/sky blade) check it out"),
    null,
    "unclosed leading delimiter around whitespace URL must not truncate"
  );
});

test("classifyUrlInput flags typoed or unsupported schemes as malformed_url instead of keyword search", () => {
  for (const raw of [
    "htps://site.example/manga/1",
    "https//site.example/manga/1",
    "https:/site.example/manga/1",
    "ftp://site.example/manga/1",
    "htps://reader.example/manga/one piece",
    "ftp://reader.example/manga/one piece",
    "https//reader.example/manga/one piece",
    "https:/reader.example/manga/one piece",
    "https:reader.example/manga/one piece",
  ]) {
    assert.equal(extractSharedUrl(raw), null, `extractSharedUrl(${raw})`);
    assert.deepEqual(classifyUrlInput(raw), { kind: "malformed_url", raw }, `input ${raw}`);
  }
});

test("classifyUrlInput cleans trailing prose punctuation on direct URLs while preserving valid URL punctuation", () => {
  const cases: ReadonlyArray<readonly [string, string]> = [
    ["https://reader.example/manga/sky-blade.", "https://reader.example/manga/sky-blade"],
    ["https://reader.example/manga/sky-blade)", "https://reader.example/manga/sky-blade"],
    ["https://reader.example/manga/sky-blade]!", "https://reader.example/manga/sky-blade"],
    ["https://reader.example/manga/sky-blade}?", "https://reader.example/manga/sky-blade"],
    ["(https://reader.example/manga/sky-blade).", "https://reader.example/manga/sky-blade"],
    ["reader.example/manga/sky-blade.", "reader.example/manga/sky-blade"],
    ["reader.example/manga/sky-blade)", "reader.example/manga/sky-blade"],
    ["//reader.example/manga/sky-blade.", "//reader.example/manga/sky-blade"],
    [
      "https://reader.example/manga/sky-blade_(2026)",
      "https://reader.example/manga/sky-blade_(2026)",
    ],
    [
      "https://reader.example/manga/sky-blade_(2026)).",
      "https://reader.example/manga/sky-blade_(2026)",
    ],
    ["https://reader.example/manga/ch-1.5", "https://reader.example/manga/ch-1.5"],
    ["https://reader.example/manga/ch-1.5.", "https://reader.example/manga/ch-1.5"],
    [
      "https://reader.example/titles?includedTags[]=action",
      "https://reader.example/titles?includedTags[]=action",
    ],
    [
      "https://reader.example/titles?includedTags[]=action]",
      "https://reader.example/titles?includedTags[]=action",
    ],
    ["https://reader.example/search?q=what?", "https://reader.example/search?q=what?"],
    ["https://spa.example/#!/read/42", "https://spa.example/#!/read/42"],
  ];

  for (const [raw, expectedUrl] of cases) {
    assert.deepEqual(
      classifyUrlInput(raw),
      { kind: "direct_link", url: expectedUrl },
      `classifyUrlInput(${raw})`
    );
  }
});

test("classifyUrlInput keeps normal search queries as keyword", () => {
  for (const query of [
    "Sky Blade",
    "solo adventure",
    "truyện hành động",
    "manga",
    "Re:Zero",
    "Steins.Gate 0",
    "Dr. Stone",
    "manga!",
  ]) {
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
