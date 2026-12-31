import type { CatalogFilterQuery, FilterAxis, FilterTagOption, SiteFilterSchema } from "../types";

export function emptyFilterSchema(): SiteFilterSchema {
  return {
    tags: [],
    extraAxes: [],
    filterEndpoint: null,
    includeTagParam: null,
    excludeTagParam: null,
    commaJoinedTags: false,
    minChaptersParam: null,
    keywordParam: null,
  };
}

export function emptyFilterQuery(): CatalogFilterQuery {
  return {
    query: null,
    includeTags: [],
    excludeTags: [],
    minChapters: null,
    updatedWithin: "any",
    extra: {},
  };
}

function dedupTagList(raw: readonly string[] | undefined): string[] {
  if (!raw || raw.length === 0) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of raw) {
    const trimmed = item.trim();
    if (!trimmed) continue;
    const key = trimmed.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      out.push(trimmed);
    }
  }
  return out;
}

export function cloneFilterQuery(q?: CatalogFilterQuery | null): CatalogFilterQuery {
  if (!q) return emptyFilterQuery();
  return {
    query: q.query ?? null,
    includeTags: [...(q.includeTags ?? [])],
    excludeTags: [...(q.excludeTags ?? [])],
    minChapters: q.minChapters ?? null,
    updatedWithin: q.updatedWithin ?? "any",
    extra: { ...(q.extra ?? {}) },
  };
}

export function normalizeFilterQuery(q?: CatalogFilterQuery | null): CatalogFilterQuery {
  if (!q) return emptyFilterQuery();
  const trimmedQuery = q.query?.trim() ?? "";
  const minCh =
    q.minChapters !== null &&
    q.minChapters !== undefined &&
    Number.isFinite(q.minChapters) &&
    q.minChapters > 0
      ? Math.floor(q.minChapters)
      : null;
  const cleanExtra: Record<string, string> = {};
  for (const [k, rawVal] of Object.entries(q.extra ?? {})) {
    const cleanKey = k.trim();
    const cleanVal = typeof rawVal === "string" ? rawVal.trim() : "";
    if (cleanKey && cleanVal) {
      cleanExtra[cleanKey] = cleanVal;
    }
  }
  return {
    query: trimmedQuery.length > 0 ? trimmedQuery : null,
    includeTags: dedupTagList(q.includeTags),
    excludeTags: dedupTagList(q.excludeTags),
    minChapters: minCh,
    updatedWithin: q.updatedWithin ?? "any",
    extra: cleanExtra,
  };
}

export function getTagFilterState(
  q: CatalogFilterQuery,
  tagId: string
): "off" | "include" | "exclude" {
  const target = tagId.trim().toLowerCase();
  if (!target) return "off";
  if (q.includeTags.some((id) => id.trim().toLowerCase() === target)) return "include";
  if (q.excludeTags.some((id) => id.trim().toLowerCase() === target)) return "exclude";
  return "off";
}

export function cycleFilterTag(q: CatalogFilterQuery, tagId: string): CatalogFilterQuery {
  const cleanId = tagId.trim();
  if (!cleanId) return cloneFilterQuery(q);
  const lower = cleanId.toLowerCase();
  const cur = getTagFilterState(q, cleanId);
  const inc = q.includeTags.filter((id) => id.trim().toLowerCase() !== lower);
  const exc = q.excludeTags.filter((id) => id.trim().toLowerCase() !== lower);
  if (cur === "off") {
    inc.push(cleanId);
  } else if (cur === "include") {
    exc.push(cleanId);
  }
  return {
    ...cloneFilterQuery(q),
    includeTags: inc,
    excludeTags: exc,
  };
}

export function removeFilterTag(q: CatalogFilterQuery, tagId: string): CatalogFilterQuery {
  const lower = tagId.trim().toLowerCase();
  if (!lower) return cloneFilterQuery(q);
  return {
    ...cloneFilterQuery(q),
    includeTags: q.includeTags.filter((id) => id.trim().toLowerCase() !== lower),
    excludeTags: q.excludeTags.filter((id) => id.trim().toLowerCase() !== lower),
  };
}

const GENERIC_DEFAULT_AXIS_VALUES = new Set(["", "-1", "all", "any"]);

export function isAxisDefaultValue(axis: FilterAxis | undefined, rawValue: string): boolean {
  const trimmed = rawValue.trim();
  const lower = trimmed.toLowerCase();
  if (GENERIC_DEFAULT_AXIS_VALUES.has(lower)) return true;
  if (axis && axis.options.length > 0) {
    const firstVal = axis.options[0].value.trim();
    if (
      trimmed === firstVal &&
      (firstVal === "0" || GENERIC_DEFAULT_AXIS_VALUES.has(firstVal.toLowerCase()))
    ) {
      return true;
    }
  }
  return false;
}

export function setAxisFilterValue(
  q: CatalogFilterQuery,
  axis: FilterAxis | undefined,
  key: string,
  rawValue: string
): CatalogFilterQuery {
  const nextExtra = { ...(q.extra ?? {}) };
  const trimmed = rawValue.trim();
  if (isAxisDefaultValue(axis, trimmed)) {
    delete nextExtra[key];
  } else {
    nextExtra[key] = trimmed;
  }
  return {
    ...cloneFilterQuery(q),
    extra: nextExtra,
  };
}

export function countActiveFilters(
  q: CatalogFilterQuery,
  schema?: SiteFilterSchema | null
): number {
  const norm = normalizeFilterQuery(q);
  let count = norm.includeTags.length + norm.excludeTags.length;
  if (norm.minChapters !== null && norm.minChapters !== undefined && norm.minChapters > 0) {
    count += 1;
  }
  if (norm.updatedWithin && norm.updatedWithin !== "any") count += 1;
  const axesByKey = new Map<string, FilterAxis>();
  for (const axis of schema?.extraAxes ?? []) {
    axesByKey.set(axis.key, axis);
  }
  for (const [key, val] of Object.entries(norm.extra)) {
    const axis = axesByKey.get(key);
    if (!isAxisDefaultValue(axis, val)) {
      count += 1;
    }
  }
  return count;
}

export function hasActiveFilters(
  q: CatalogFilterQuery,
  schema?: SiteFilterSchema | null
): boolean {
  if (q.query && q.query.trim().length > 0) return true;
  return countActiveFilters(q, schema) > 0;
}

export function filterQuerySignature(q?: CatalogFilterQuery | null): string {
  const norm = normalizeFilterQuery(q);
  const inc = [...norm.includeTags].map((t) => t.toLowerCase()).sort();
  const exc = [...norm.excludeTags].map((t) => t.toLowerCase()).sort();
  const extraEntries = Object.entries(norm.extra).sort(([a], [b]) => a.localeCompare(b));
  return JSON.stringify({
    q: norm.query,
    inc,
    exc,
    minCh: norm.minChapters,
    upd: norm.updatedWithin ?? "any",
    extra: extraEntries,
  });
}

export function mergeFilterSchemas(
  existing?: SiteFilterSchema | null,
  incoming?: SiteFilterSchema | null
): SiteFilterSchema {
  if (!existing && !incoming) return emptyFilterSchema();
  if (!existing) return { ...emptyFilterSchema(), ...incoming };
  if (!incoming) return { ...emptyFilterSchema(), ...existing };

  const tags: FilterTagOption[] = [];
  const byId = new Map<string, number>();

  const pushTag = (tag: FilterTagOption) => {
    const idKey = tag.id.trim().toLowerCase();
    if (!idKey) return;
    const prevIdx = byId.get(idKey);
    if (prevIdx !== undefined) {
      if (!tags[prevIdx].url && tag.url) {
        tags[prevIdx] = { ...tags[prevIdx], url: tag.url };
      }
      return;
    }
    byId.set(idKey, tags.length);
    tags.push({ ...tag });
  };

  for (const tag of incoming.tags ?? []) pushTag(tag);
  for (const tag of existing.tags ?? []) pushTag(tag);

  const extraAxes: FilterAxis[] = (incoming.extraAxes ?? []).map((axis) => ({
    ...axis,
    options: axis.options.map((opt) => ({ ...opt })),
  }));
  for (const oldAxis of existing.extraAxes ?? []) {
    const target = extraAxes.find((a) => a.key.toLowerCase() === oldAxis.key.toLowerCase());
    if (target) {
      for (const opt of oldAxis.options) {
        if (!target.options.some((o) => o.value === opt.value)) {
          target.options.push({ ...opt });
        }
      }
    } else {
      extraAxes.push({
        ...oldAxis,
        options: oldAxis.options.map((opt) => ({ ...opt })),
      });
    }
  }

  return {
    filterEndpoint: incoming.filterEndpoint ?? existing.filterEndpoint ?? null,
    includeTagParam: incoming.includeTagParam ?? existing.includeTagParam ?? null,
    excludeTagParam: incoming.excludeTagParam ?? existing.excludeTagParam ?? null,
    commaJoinedTags: Boolean(incoming.commaJoinedTags || existing.commaJoinedTags),
    minChaptersParam: incoming.minChaptersParam ?? existing.minChaptersParam ?? null,
    keywordParam: incoming.keywordParam ?? existing.keywordParam ?? null,
    tags,
    extraAxes,
  };
}

function schemaSignature(s: SiteFilterSchema | null | undefined): string {
  if (!s) return "";
  return JSON.stringify({
    ep: s.filterEndpoint ?? null,
    inc: s.includeTagParam ?? null,
    exc: s.excludeTagParam ?? null,
    comma: Boolean(s.commaJoinedTags),
    minCh: s.minChaptersParam ?? null,
    kw: s.keywordParam ?? null,
    tags: s.tags.map((t) => `${t.id}|${t.label}|${t.url ?? ""}`),
    axes: s.extraAxes.map((a) => `${a.key}:${a.options.map((o) => o.value).join(",")}`),
  });
}

const FILTERED_PATH_SEGMENTS = [
  "/tim-kiem",
  "/tim-truyen-nang-cao",
  "/the-loai/",
  "/tim-truyen/",
  "/genre/",
  "/genres/",
  "/manga-genre/",
  "/tag/",
  "/tags/",
  "/category/",
  "/danh-muc/",
  "/fenlei/",
  "/leibie/",
  "/theme/",
  "/themes/",
  "/genero/",
  "/generos/",
  "/categorie/",
  "/kategori/",
  "/search",
];

const FILTERED_QUERY_KEYS = new Set([
  "category",
  "notcategory",
  "minchapter",
  "genre",
  "genre[]",
  "genres",
  "genres[]",
  "genres_in",
  "genre_in",
  "genres_ex",
  "notgenres",
  "tag[]",
  "tags[]",
  "tags_in",
  "tag_in",
  "tag",
  "tags",
  "includedtags",
  "includedtags[]",
  "excludedtags",
  "excludedtags[]",
  "updatedatsince",
  "s",
  "q",
  "keyword",
]);

export function isFilteredOrTagUrl(rawUrl: string): boolean {
  const trimmed = rawUrl.trim();
  if (!trimmed) return false;
  try {
    const normalized = trimmed.includes("://") ? trimmed : `https://${trimmed}`;
    const parsed = new URL(normalized);
    const pathLow = parsed.pathname.toLowerCase();
    if (FILTERED_PATH_SEGMENTS.some((seg) => pathLow.includes(seg))) {
      return true;
    }
    for (const [k, v] of parsed.searchParams.entries()) {
      if (v.trim() && FILTERED_QUERY_KEYS.has(k.toLowerCase())) {
        return true;
      }
    }
    return false;
  } catch {
    return false;
  }
}

export function resolveUnfilteredBaseUrl(
  currentUrl: string,
  storedBaseUrl?: string | null
): string {
  if (storedBaseUrl && storedBaseUrl.trim() && !isFilteredOrTagUrl(storedBaseUrl)) {
    return storedBaseUrl.trim();
  }
  const trimmed = currentUrl.trim();
  if (!trimmed) return "";
  if (!isFilteredOrTagUrl(trimmed)) {
    return trimmed;
  }
  try {
    const normalized = trimmed.includes("://") ? trimmed : `https://${trimmed}`;
    const parsed = new URL(normalized);
    return `${parsed.origin}/`;
  } catch {
    return trimmed;
  }
}

export function filterKeyFor(sourceId?: number | null, url?: string | null): string {
  if (sourceId !== undefined && sourceId !== null) {
    return `src:${sourceId}`;
  }
  if (url) {
    try {
      const normalized = url.includes("://") ? url : `https://${url}`;
      const host = new URL(normalized).hostname.replace(/^(www\.|m\.)/i, "").toLowerCase();
      return `host:${host}`;
    } catch {
      return `raw:${url.toLowerCase()}`;
    }
  }
  return "default";
}

class WebFilterStore {
  private queries = $state<Record<string, CatalogFilterQuery>>({});
  private schemas = $state<Record<string, SiteFilterSchema>>({});
  private baseUrls = $state<Record<string, string>>({});

  getQuery(key: string): CatalogFilterQuery {
    return cloneFilterQuery(this.queries[key]);
  }

  setQuery(key: string, query: CatalogFilterQuery) {
    const norm = normalizeFilterQuery(query);
    if (filterQuerySignature(this.queries[key]) === filterQuerySignature(norm)) {
      return;
    }
    this.queries = {
      ...this.queries,
      [key]: norm,
    };
  }

  resetQuery(key: string) {
    const empty = emptyFilterQuery();
    if (filterQuerySignature(this.queries[key]) === filterQuerySignature(empty)) {
      return;
    }
    this.queries = {
      ...this.queries,
      [key]: empty,
    };
  }

  getSchema(key: string): SiteFilterSchema | null {
    return this.schemas[key] ?? null;
  }

  setSchema(key: string, schema: SiteFilterSchema) {
    const existing = this.schemas[key] ?? null;
    const merged = mergeFilterSchemas(existing, schema);
    if (existing && schemaSignature(existing) === schemaSignature(merged)) {
      return;
    }
    this.schemas = {
      ...this.schemas,
      [key]: merged,
    };
  }

  getBaseUrl(key: string): string | null {
    return this.baseUrls[key] ?? null;
  }

  setBaseUrl(key: string, url: string) {
    const trimmed = url.trim();
    if (!trimmed || isFilteredOrTagUrl(trimmed)) return;
    if (this.baseUrls[key] === trimmed) return;
    this.baseUrls = {
      ...this.baseUrls,
      [key]: trimmed,
    };
  }
}

export const webFilterStore = new WebFilterStore();
