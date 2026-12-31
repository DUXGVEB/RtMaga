import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import type { FilterAxis, SiteFilterSchema } from "../src/lib/types.ts";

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

  const withAction = wf.cycleFilterTag(initial, "26");
  assert.deepEqual(initial.includeTags, [], "original query must not be mutated");
  assert.deepEqual(withAction.includeTags, ["26"]);
  assert.equal(wf.getTagFilterState(withAction, "26"), "include");
  assert.equal(wf.countActiveFilters(withAction, sampleSchema), 1);

  const withTwo = wf.cycleFilterTag(withAction, "28");
  assert.deepEqual(withTwo.includeTags, ["26", "28"]);
  assert.equal(wf.countActiveFilters(withTwo, sampleSchema), 2);

  const actionExcluded = wf.cycleFilterTag(withTwo, "26");
  assert.deepEqual(actionExcluded.includeTags, ["28"]);
  assert.deepEqual(actionExcluded.excludeTags, ["26"]);
  assert.equal(wf.getTagFilterState(actionExcluded, "26"), "exclude");
  assert.equal(wf.countActiveFilters(actionExcluded, sampleSchema), 2);

  const actionCleared = wf.cycleFilterTag(actionExcluded, "26");
  assert.deepEqual(actionCleared.includeTags, ["28"]);
  assert.deepEqual(actionCleared.excludeTags, []);
  assert.equal(wf.getTagFilterState(actionCleared, "26"), "off");

  const cleared = wf.removeFilterTag(actionCleared, "28");
  assert.deepEqual(cleared.includeTags, []);
  assert.deepEqual(cleared.excludeTags, []);
  assert.equal(wf.hasActiveFilters(cleared, sampleSchema), false);
});

test("Generic status='0' (Ongoing) remains active while default sentinel options clear cleanly", () => {
  const base = wf.emptyFilterQuery();

  const ongoing = wf.setAxisFilterValue(base, demoStatusAxis, "status", "0");
  assert.equal(ongoing.extra.status, "0");
  assert.equal(wf.countActiveFilters(ongoing, sampleSchema), 1);
  assert.equal(wf.hasActiveFilters(ongoing, sampleSchema), true);

  const resetStatus = wf.setAxisFilterValue(ongoing, demoStatusAxis, "status", "-1");
  assert.equal(resetStatus.extra.status, undefined);
  assert.equal(wf.hasActiveFilters(resetStatus, sampleSchema), false);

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

  assert.equal(
    wf.resolveUnfilteredBaseUrl(
      "https://catalog.example.vn/tim-kiem-nang-cao.html?category=26",
      "https://catalog.example.vn"
    ),
    "https://catalog.example.vn"
  );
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

test("tag filter bar locks all controls while applying and uses fast settings reveal animation", () => {
  const dir = path.dirname(fileURLToPath(import.meta.url));
  const filterBarSrc = fs.readFileSync(
    path.resolve(dir, "../src/lib/components/WebFilterBar.svelte"),
    "utf8"
  );
  const browseSrc = fs.readFileSync(path.resolve(dir, "../src/pages/Browse.svelte"), "utf8");

  const sourcePanelSrc = fs.readFileSync(
    path.resolve(dir, "../src/lib/components/SourceManagerPanel.svelte"),
    "utf8"
  );

  assert.match(filterBarSrc, /aria-busy=\{locked\}/);
  assert.match(filterBarSrc, /inert=\{locked\}/);
  assert.match(filterBarSrc, /transition-duration:\s*140ms;/);
  assert.match(filterBarSrc, /quickCollapseReveal\|local=\{\{\s*duration:\s*140\s*\}\}/);
  assert.match(sourcePanelSrc, /quickCollapseReveal\|local=\{\{\s*duration:\s*140\s*\}\}/);
  assert.match(filterBarSrc, /function toggleExpanded\(\)\s*\{\s*if \(applying\) return;/);
  assert.match(filterBarSrc, /function cycleTag\(tagId: string\)\s*\{\s*if \(applying\) return;/);
  assert.match(browseSrc, /inert=\{loading\}/);
  assert.match(browseSrc, /function navigateCategory\(nextUrl: string\)\s*\{\s*if \(loading\) return;/);
  assert.match(browseSrc, /glassMenu\|local=\{\{\s*origin:\s*"top right",\s*duration:\s*170\s*\}\}/);
  assert.match(
    filterBarSrc,
    /const locked = \$derived\(applying \|\| loadingSchema\);/,
    "WebFilterBar must lock controls during both applying and loadingSchema"
  );
  assert.match(
    sourcePanelSrc,
    /bind:value=\{searchQuery\}[\s\S]{0,160}disabled=\{applyingFilter \|\| loadingFilterSchema\}/,
    "SourceManagerPanel search input must lock while tag filter is loading or applying"
  );
  assert.match(
    browseSrc,
    /bind:value=\{jumpPageInput\}[\s\S]{0,160}disabled=\{loading\}/,
    "Browse jump-page input must lock while catalog is loading"
  );
});
