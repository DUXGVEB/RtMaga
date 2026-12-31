import assert from "node:assert/strict";
import test from "node:test";
import {
  classifySourceBarRoute,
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
  assert.equal(isLikelyDirectContentUrl("https://site.example/index.php?page=post&s=view&id=1000001"), true);
  assert.equal(isLikelyDirectContentUrl("https://site.example/author/creator-a"), false);
});

test("classifySourceBarRoute separates extension indexes, binary packages, direct content, and regular sites", () => {
  assert.equal(
    classifySourceBarRoute("https://repo.example/index.pb").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://repo.example/repo/index.min.json").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://repo.example/sources.json").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://repo.example/versioning.json").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://repo.example/repo.json").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://github.com/demo/ext-repo").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://repo.example/pkg/ext.apk").route,
    "unsupported_binary_package",
  );
  assert.equal(
    classifySourceBarRoute("https://repo.example/pkg/ext.aix").route,
    "unsupported_binary_package",
  );
  assert.equal(
    classifySourceBarRoute("https://repo.example/pkg/ext.wasm").route,
    "unsupported_binary_package",
  );
  assert.equal(
    classifySourceBarRoute("https://site.example/extensions").route,
    "ambiguous_web",
  );
  assert.equal(
    classifySourceBarRoute("https://site.example/").route,
    "source_site",
  );
  assert.equal(
    classifySourceBarRoute("https://site.example/manga/sky-blade").route,
    "direct_content",
  );
  assert.equal(classifySourceBarRoute("not a url").route, "invalid");
});

test("classifySourceBarRoute handles custom json/json.gz, forge branches, static pages, hyphenated ext paths, and deep-link repo URLs", () => {
  assert.equal(
    classifySourceBarRoute("https://repo.example/v2/extensions.json").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://repo.example/repo/index.json.gz").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://forge.example/demo/ext-repo/src/branch/main/index.min.json").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://forge.example/demo/ext-repo/src/branch/main").route,
    "extension_candidate",
  );
  assert.equal(
    classifySourceBarRoute("https://demo.pages.example/").route,
    "ambiguous_web",
  );
  assert.equal(
    classifySourceBarRoute("https://demo.pages.example/manga-extensions").route,
    "ambiguous_web",
  );
  assert.equal(
    classifySourceBarRoute("https://extensions.site.example/").route,
    "ambiguous_web",
  );
  assert.equal(
    classifySourceBarRoute("https://site.example/ext-repo").route,
    "ambiguous_web",
  );
  assert.deepEqual(
    classifySourceBarRoute(
      "readerapp://add-repo?url=https%3A%2F%2Frepo.example%2Findex.min.json",
    ),
    {
      route: "extension_candidate",
      url: "https://repo.example/index.min.json",
    },
  );
  assert.deepEqual(
    classifySourceBarRoute(
      "readerapp://add-repo?url=https://repo.example/sources.json",
    ),
    {
      route: "extension_candidate",
      url: "https://repo.example/sources.json",
    },
  );
  assert.equal(
    classifySourceBarRoute("readerapp://add-repo?url=javascript:alert(1)").route,
    "invalid",
  );
});
