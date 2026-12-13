import assert from "node:assert/strict";
import test from "node:test";
import type { FilterAxis, SiteFilterSchema } from "../src/lib/types.ts";

// Provide a minimal Svelte 5 `$state` rune shim so the real production store runs in pure Node tests.
(globalThis as unknown as { $state?: <T>(v: T) => T }).$state = <T>(v: T): T => v;

const wf = await import("../src/lib/stores/webFilter.svelte.ts");

const demoStatusAxis: FilterAxis = {
  key: "status",
  label: "Tình trạng",
  kind: "single_select",
  options: [
    { value: "-1", label: "Tất cả" },
    { value: "0", label: "Đang tiến hành" },
    { value: "2", label: "Hoàn thành" },
  ],
};

const demoCountryAxis: FilterAxis = {
  key: "country",
  label: "Quốc gia",
  kind: "single_select",
  options: [
    { value: "0", label: "Tất cả" },
    { value: "4", label: "Nhật Bản" },
  ],
};

const sampleSchema: SiteFilterSchema = {
  filterEndpoint: "https://catalog.example.vn/tim-kiem-nang-cao.html",
  includeTagParam: "category",
  excludeTagParam: "notcategory",
  commaJoinedTags: true,
  minChaptersParam: "minchapter",
  keywordParam: null,
  tags: [
    { id: "26", label: "Action", url: "https://catalog.example.vn/the-loai/action-26.html" },
    { id: "28", label: "Comedy", url: "https://catalog.example.vn/the-loai/comedy-28.html" },
    { id: "44", label: "Horror", url: "https://catalog.example.vn/the-loai/horror-44.html" },
  ],
  extraAxes: [demoStatusAxis, demoCountryAxis],
};

test("tag selection, multi-tag selection, exclude cycling, and deselection update immutably", () => {
  const initial = wf.emptyFilterQuery();
  assert.equal(wf.hasActiveFilters(initial, sampleSchema), false);

  // 1st click: off -> include
  const withAction = wf.cycleFilterTag(initial, "26");
  assert.deepEqual(initial.includeTags, [], "original query must not be mutated");
  assert.deepEqual(withAction.includeTags, ["26"]);
  assert.equal(wf.getTagFilterState(withAction, "26"), "include");
  assert.equal(wf.countActiveFilters(withAction, sampleSchema), 1);

  // Multi-tag selection
  const withTwo = wf.cycleFilterTag(withAction, "28");
  assert.deepEqual(withTwo.includeTags, ["26", "28"]);
  assert.equal(wf.countActiveFilters(withTwo, sampleSchema), 2);

  // 2nd click on tag 26: include -> exclude
  const actionExcluded = wf.cycleFilterTag(withTwo, "26");
  assert.deepEqual(actionExcluded.includeTags, ["28"]);
  assert.deepEqual(actionExcluded.excludeTags, ["26"]);
  assert.equal(wf.getTagFilterState(actionExcluded, "26"), "exclude");
  assert.equal(wf.countActiveFilters(actionExcluded, sampleSchema), 2);

  // 3rd click on tag 26: exclude -> off
  const actionCleared = wf.cycleFilterTag(actionExcluded, "26");
  assert.deepEqual(actionCleared.includeTags, ["28"]);
  assert.deepEqual(actionCleared.excludeTags, []);
  assert.equal(wf.getTagFilterState(actionCleared, "26"), "off");

  // 1-click remove of last tag restores completely unfiltered query
  const cleared = wf.removeFilterTag(actionCleared, "28");
  assert.deepEqual(cleared.includeTags, []);
  assert.deepEqual(cleared.excludeTags, []);
  assert.equal(wf.hasActiveFilters(cleared, sampleSchema), false);
});

test("Generic status='0' (Ongoing) remains active while default sentinel options clear cleanly", () => {
  const base = wf.emptyFilterQuery();

  // Selecting status="0" (Ongoing) where option[0] is "-1" MUST be preserved!
  const ongoing = wf.setAxisFilterValue(base, demoStatusAxis, "status", "0");
  assert.equal(ongoing.extra.status, "0");
  assert.equal(wf.countActiveFilters(ongoing, sampleSchema), 1);
  assert.equal(wf.hasActiveFilters(ongoing, sampleSchema), true);

  // Returning status to "-1" ("Tất cả") clears status cleanly
  const resetStatus = wf.setAxisFilterValue(ongoing, demoStatusAxis, "status", "-1");
  assert.equal(resetStatus.extra.status, undefined);
  assert.equal(wf.hasActiveFilters(resetStatus, sampleSchema), false);

  // Country option[0] IS "0" ("Tất cả"), so "0" clears country while "4" activates it
  const japan = wf.setAxisFilterValue(base, demoCountryAxis, "country", "4");
  assert.equal(japan.extra.country, "4");
  const allCountries = wf.setAxisFilterValue(japan, demoCountryAxis, "country", "0");
  assert.equal(allCountries.extra.country, undefined);
});

test("filterQuerySignature is order-independent for tags and distinguishes filtered vs unfiltered", () => {
  const q1 = { ...wf.emptyFilterQuery(), includeTags: ["26", "28"] };
  const q2 = { ...wf.emptyFilterQuery(), includeTags: ["28", "26", "26"] };
  const qEmpty = wf.emptyFilterQuery();
  const qExc = { ...wf.emptyFilterQuery(), excludeTags: ["26", "28"] };

  assert.equal(wf.filterQuerySignature(q1), wf.filterQuerySignature(q2));
  assert.notEqual(wf.filterQuerySignature(q1), wf.filterQuerySignature(qEmpty));
  assert.notEqual(wf.filterQuerySignature(q1), wf.filterQuerySignature(qExc));
});

test("mergeFilterSchemas preserves previously discovered tags when filtered page returns empty schema", () => {
  const sparse: SiteFilterSchema = {
    ...wf.emptyFilterSchema(),
    tags: [{ id: "26", label: "Action", url: null }],
  };
  const merged = wf.mergeFilterSchemas(sampleSchema, sparse);
  assert.equal(merged.tags.length, 3);
  assert.equal(merged.filterEndpoint, sampleSchema.filterEndpoint);
  assert.equal(merged.includeTagParam, "category");
  assert.equal(merged.extraAxes.length, 2);

  // Empty incoming schema from a search/filtered page must NEVER wipe existing tags
  const mergedEmpty = wf.mergeFilterSchemas(sampleSchema, wf.emptyFilterSchema());
  assert.equal(mergedEmpty.tags.length, 3);
});

test("resolveUnfilteredBaseUrl restores unfiltered catalog when deselecting last tag", () => {
  assert.equal(
    wf.isFilteredOrTagUrl("https://catalog.example.vn/tim-kiem-nang-cao.html?category=26"),
    true
  );
  assert.equal(wf.isFilteredOrTagUrl("https://example.com/genre/action"), true);
  assert.equal(wf.isFilteredOrTagUrl("https://example.com/manga"), false);

  // Uses stored unfiltered base URL when available
  assert.equal(
    wf.resolveUnfilteredBaseUrl(
      "https://catalog.example.vn/tim-kiem-nang-cao.html?category=26",
      "https://catalog.example.vn"
    ),
    "https://catalog.example.vn"
  );
  // Falls back to origin root if no unfiltered base URL was stored
  assert.equal(
    wf.resolveUnfilteredBaseUrl("https://example.com/genre/action", null),
    "https://example.com/"
  );
});

test("webFilterStore persists queries, merges schemas monotonically, and protects base URLs", () => {
  const key = wf.filterKeyFor(42, "https://catalog.example.vn");
  assert.equal(key, "src:42");

  wf.webFilterStore.setBaseUrl(key, "https://catalog.example.vn");
  wf.webFilterStore.setBaseUrl(
    key,
    "https://catalog.example.vn/tim-kiem-nang-cao.html?category=26"
  );
  assert.equal(
    wf.webFilterStore.getBaseUrl(key),
    "https://catalog.example.vn",
    "filtered URL must never overwrite the stored unfiltered base URL"
  );

  wf.webFilterStore.setSchema(key, sampleSchema);
  wf.webFilterStore.setSchema(key, wf.emptyFilterSchema());
  assert.equal(wf.webFilterStore.getSchema(key)?.tags.length, 3);

  const selected = wf.cycleFilterTag(wf.emptyFilterQuery(), "26");
  wf.webFilterStore.setQuery(key, selected);
  assert.deepEqual(wf.webFilterStore.getQuery(key).includeTags, ["26"]);

  wf.webFilterStore.resetQuery(key);
  assert.deepEqual(wf.webFilterStore.getQuery(key).includeTags, []);
  assert.equal(wf.hasActiveFilters(wf.webFilterStore.getQuery(key), sampleSchema), false);
});
