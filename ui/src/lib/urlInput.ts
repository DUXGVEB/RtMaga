export type ClassifiedUrlInput =
  | { kind: "direct_link"; url: string }
  | { kind: "malformed_url"; raw: string }
  | { kind: "keyword"; query: string };

const INVISIBLE_CHARS_RE = /[\u200B-\u200D\uFEFF\u2060]/g;
const EMBEDDED_URL_RE = /(?:https?|rtmaga):\/\/[^\s<>"'`]+/i;
const VALID_SCHEME_RE = /^(?:https?|rtmaga):\/\//i;
const PROTOCOL_RELATIVE_RE = /^\/\/[^\s/]+\.[^\s]+$/i;
const MALFORMED_SCHEME_RE =
  /^(?:[a-z][a-z0-9+.-]*:\/\/|https?\/\/[^\s]+|https?:\/[^/\s])/i;
const HOST_LABEL_RE = /^[\p{L}\p{N}](?:[\p{L}\p{N}-]{0,61}[\p{L}\p{N}])?$/u;
const PUNYCODE_TLD_RE = /^xn--[a-z0-9-]{2,}$/i;
const ALPHA_TLD_RE = /^[\p{L}]{2,}$/u;

const CATALOG_SINGLE_SEGMENTS: ReadonlySet<string> = new Set([
  "manga",
  "mangas",
  "comic",
  "comics",
  "series",
  "titles",
  "books",
  "book",
  "booklist",
  "mangalist",
  "comiclist",
  "webtoon",
  "webtoons",
  "toon",
  "toons",
  "manhwa",
  "manhua",
  "truyen-tranh",
  "truyen",
  "truyen-tranh-moi",
  "truyen-moi",
  "truyen-tranh-hot",
  "truyen-tranh-full",
  "truyen-moi-cap-nhat",
  "truyen-full",
  "truyen-hot",
  "tim-truyen",
  "tim-truyen-nang-cao",
  "trang-chu",
  "home",
  "home-page",
  "xep-hang",
  "latest",
  "latest-updates",
  "latest-releases",
  "updates",
  "releases",
  "new-releases",
  "popular",
  "trending",
  "ranking",
  "rankings",
  "browse",
  "catalog",
  "directory",
  "library",
  "archive",
  "discover",
  "explore",
  "genres",
  "the-loai",
  "danh-sach",
  "new",
  "newest",
  "recent",
  "completed",
  "ongoing",
  "hot",
  "top",
  "top-manga",
  "list",
  "all",
  "weekly",
  "daily",
  "best",
  "free",
  "oneshot",
  "yomikiri",
  "shuku",
  "fenlei",
  "leibie",
  "mulu",
  "paihang",
  "gengxin",
  "works",
  "serial",
  "rensai",
  "ichiran",
  "shinchaku",
  "magazine",
]);

const CATALOG_PREFIX_SEGMENTS: ReadonlySet<string> = new Set([
  "search",
  "tim-kiem",
  "tim-truyen",
  "tim-truyen-nang-cao",
  "category",
  "categories",
  "genre",
  "genres",
  "tag",
  "tags",
  "the-loai",
  "danh-sach",
  "danh-muc",
  "fenlei",
  "leibie",
  "theme",
  "themes",
  "genero",
  "generos",
  "categorie",
  "kategori",
  "label",
  "magazine",
  "collection",
  "author",
  "authors",
  "artist",
  "artists",
  "tac-gia",
  "nhom-dich",
  "group",
  "scanlator",
  "ranking",
  "rankings",
  "xep-hang",
  "browse",
  "list",
  "status",
  "year",
  "type",
  "sort",
]);

const LOCALE_SEGMENTS: ReadonlySet<string> = new Set([
  "en",
  "vi",
  "zh",
  "zh-cn",
  "zh-tw",
  "zh-hant",
  "zh-hans",
  "ja",
  "jp",
  "ko",
  "kr",
  "th",
]);

const SEARCH_QUERY_KEYS: ReadonlySet<string> = new Set([
  "q",
  "s",
  "search",
  "keyword",
  "query",
  "genre",
  "genres",
  "tag",
  "tags",
  "category",
]);

export function stripInvisibleChars(raw: string): string {
  return raw.replace(INVISIBLE_CHARS_RE, "");
}

function unwrapPairedDelimiters(raw: string): string {
  let out = raw.trim();
  const pairs: ReadonlyArray<readonly [string, string]> = [
    ["<", ">"],
    ['"', '"'],
    ["'", "'"],
    ["(", ")"],
    ["[", "]"],
  ];
  let changed = true;
  while (changed) {
    changed = false;
    for (const [open, close] of pairs) {
      if (out.startsWith(open) && out.endsWith(close) && out.length > 2) {
        out = out.slice(1, -1).trim();
        changed = true;
      }
    }
  }
  return out.replace(/[,;]+$/, "").trim();
}

function trimTrailingProsePunctuation(url: string): string {
  let out = url.trim();
  while (out.length > 0) {
    const last = out[out.length - 1];
    if (last === "," || last === ";" || last === "." || last === "!" || last === "?" && out.endsWith("?")) {
      if (last === "?" && out.indexOf("?") === out.length - 1) {
        out = out.slice(0, -1);
        continue;
      }
      if (last === "," || last === ";" || last === "." || last === "!") {
        out = out.slice(0, -1);
        continue;
      }
    }
    if (last === ")" && countChar(out, ")") > countChar(out, "(")) {
      out = out.slice(0, -1);
      continue;
    }
    if (last === "]" && countChar(out, "]") > countChar(out, "[")) {
      out = out.slice(0, -1);
      continue;
    }
    if (last === "}" && countChar(out, "}") > countChar(out, "{")) {
      out = out.slice(0, -1);
      continue;
    }
    break;
  }
  return out;
}

function countChar(str: string, ch: string): number {
  let count = 0;
  for (let i = 0; i < str.length; i += 1) {
    if (str[i] === ch) count += 1;
  }
  return count;
}

export function extractSharedUrl(raw: string): string | null {
  const cleaned = stripInvisibleChars(raw).trim();
  if (!cleaned) return null;
  const match = EMBEDDED_URL_RE.exec(cleaned);
  if (match?.[0]) {
    const candidate = trimTrailingProsePunctuation(match[0]);
    if (candidate.length > 0 && VALID_SCHEME_RE.test(candidate)) {
      return candidate;
    }
  }
  return null;
}

function isValidBareDomainUrl(candidate: string): boolean {
  if (!candidate || /\s/.test(candidate)) return false;
  let splitIdx = candidate.length;
  for (const sep of ["/", "?", "#"]) {
    const idx = candidate.indexOf(sep);
    if (idx !== -1 && idx < splitIdx) {
      splitIdx = idx;
    }
  }
  let authority = candidate.slice(0, splitIdx);
  if (!authority || authority.includes("@")) return false;

  const colonIdx = authority.lastIndexOf(":");
  if (colonIdx !== -1) {
    const portStr = authority.slice(colonIdx + 1);
    if (!/^\d{1,5}$/.test(portStr)) return false;
    const portNum = Number(portStr);
    if (portNum < 1 || portNum > 65535) return false;
    authority = authority.slice(0, colonIdx);
  }

  if (
    !authority.includes(".") ||
    authority.startsWith(".") ||
    authority.endsWith(".") ||
    authority.includes("..")
  ) {
    return false;
  }

  const labels = authority.split(".");
  if (labels.length < 2) return false;
  for (const label of labels) {
    if (!HOST_LABEL_RE.test(label)) return false;
  }
  const tld = labels[labels.length - 1];
  return PUNYCODE_TLD_RE.test(tld) || ALPHA_TLD_RE.test(tld);
}

export function classifyUrlInput(raw: string): ClassifiedUrlInput {
  const cleaned = stripInvisibleChars(raw).trim();
  if (!cleaned) {
    return { kind: "keyword", query: "" };
  }

  if (/\s/.test(cleaned)) {
    const embedded = extractSharedUrl(cleaned);
    if (embedded) {
      return { kind: "direct_link", url: embedded };
    }
    return { kind: "keyword", query: cleaned };
  }

  const unwrapped = unwrapPairedDelimiters(cleaned);
  const withoutTrailingDot = unwrapped.includes("/") ? unwrapped : unwrapped.replace(/\.+$/, "");

  if (VALID_SCHEME_RE.test(withoutTrailingDot)) {
    return { kind: "direct_link", url: withoutTrailingDot };
  }
  if (PROTOCOL_RELATIVE_RE.test(withoutTrailingDot)) {
    return { kind: "direct_link", url: withoutTrailingDot };
  }
  if (MALFORMED_SCHEME_RE.test(withoutTrailingDot)) {
    return { kind: "malformed_url", raw: withoutTrailingDot };
  }
  if (isValidBareDomainUrl(withoutTrailingDot)) {
    return { kind: "direct_link", url: withoutTrailingDot };
  }

  return { kind: "keyword", query: cleaned };
}

export function isLikelyDirectLink(raw: string): boolean {
  return classifyUrlInput(raw).kind === "direct_link";
}

export function isLikelyDirectContentUrl(raw: string): boolean {
  const classified = classifyUrlInput(raw);
  if (classified.kind !== "direct_link") return false;
  const target = classified.url;
  if (/^rtmaga:\/\//i.test(target)) return true;

  try {
    const normalized = target.startsWith("//")
      ? `https:${target}`
      : VALID_SCHEME_RE.test(target)
        ? target
        : `https://${target}`;
    const parsed = new URL(normalized);

    const isBooruPost =
      parsed.searchParams.get("page")?.toLowerCase() === "post" &&
      parsed.searchParams.get("s")?.toLowerCase() === "view" &&
      /^\d+$/.test(parsed.searchParams.get("id") ?? "");
    if (!isBooruPost) {
      for (const [k, v] of parsed.searchParams.entries()) {
        if (v.trim() && SEARCH_QUERY_KEYS.has(k.toLowerCase())) {
          return false;
        }
      }
    }

    let rawPath = parsed.pathname.replace(/^\/+|\/+$/g, "").toLowerCase();
    if (!rawPath && parsed.hash) {
      const hashRoute = parsed.hash.replace(/^#!?\/?/, "").split("?")[0];
      rawPath = hashRoute.replace(/^\/+|\/+$/g, "").toLowerCase();
    }
    if (!rawPath) return false;

    const segments = rawPath.split("/").filter(Boolean);
    if (segments.length === 0) return false;
    if (segments.length === 1 && CATALOG_SINGLE_SEGMENTS.has(segments[0])) {
      return false;
    }
    if (
      segments.length === 2 &&
      LOCALE_SEGMENTS.has(segments[0]) &&
      CATALOG_SINGLE_SEGMENTS.has(segments[1])
    ) {
      return false;
    }
    if (CATALOG_PREFIX_SEGMENTS.has(segments[0])) {
      return false;
    }
    if (
      segments.length >= 2 &&
      LOCALE_SEGMENTS.has(segments[0]) &&
      CATALOG_PREFIX_SEGMENTS.has(segments[1])
    ) {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}

export type SourceBarRoute =
  | "direct_content"
  | "extension_candidate"
  | "unsupported_binary_package"
  | "source_site"
  | "ambiguous_web"
  | "invalid";

export interface SourceBarRouteResult {
  route: SourceBarRoute;
  url?: string;
}

const UNSUPPORTED_BINARY_SUFFIXES: readonly string[] = [
  ".apk",
  ".aix",
  ".wasm",
  ".cs3",
  ".zip",
  ".stt",
  ".dex",
  ".jar",
  ".tgz",
  ".tar.gz",
  ".aab",
  ".pbapp",
];

const DIRECT_INDEX_FILENAMES: ReadonlySet<string> = new Set([
  "index.pb",
  "index.pb.gz",
  "index.min.json",
  "index.json",
  "manga_index.json",
  "sources.json",
  "versioning.json",
  "repo.json",
  "plugins.json",
  "manifest.json",
  "extension.json",
  "runners.json",
]);

const CODE_RAW_HOSTS: ReadonlySet<string> = new Set([
  "raw.githubusercontent.com",
  "gist.githubusercontent.com",
]);

const CODE_FORGE_HOSTS: ReadonlySet<string> = new Set([
  "github.com",
  "gitlab.com",
]);

const STATIC_HOST_PARENT_LABELS: ReadonlySet<string> = new Set([
  "github",
  "gitlab",
  "pages",
]);

const EXT_SUBDOMAIN_LABELS: ReadonlySet<string> = new Set([
  "ext",
  "extension",
  "extensions",
  "repo",
  "repos",
  "plugin",
  "plugins",
  "source",
  "sources",
  "gist",
]);

const AMBIGUOUS_EXT_SEGMENTS: ReadonlySet<string> = new Set([
  "extension",
  "extensions",
  "repo",
  "repos",
  "plugins",
  "source-list",
  "sourcelist",
  "sources-list",
]);

const AMBIGUOUS_EXT_TOKENS: ReadonlySet<string> = new Set([
  "extension",
  "extensions",
  "repo",
  "repos",
  "plugin",
  "plugins",
  "sourcelist",
]);

const EMBEDDED_URL_PARAM_KEYS: ReadonlySet<string> = new Set([
  "url",
  "repo",
  "repourl",
  "index",
  "source",
  "sourceurl",
]);

export function unwrapEmbeddedExtensionUrl(raw: string): string | null {
  const cleaned = unwrapPairedDelimiters(stripInvisibleChars(raw));
  if (!cleaned || VALID_SCHEME_RE.test(cleaned)) return null;
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(cleaned)) return null;
  try {
    const parsed = new URL(cleaned);
    for (const [key, value] of parsed.searchParams.entries()) {
      if (!EMBEDDED_URL_PARAM_KEYS.has(key.toLowerCase())) continue;
      const candidate = value.trim();
      if (/^https?:\/\//i.test(candidate)) {
        const inner = classifyUrlInput(candidate);
        if (inner.kind === "direct_link" && /^https?:\/\//i.test(inner.url)) {
          return inner.url;
        }
      }
    }
  } catch {
    return null;
  }
  return null;
}

function isStaticOrExtensionSubdomain(host: string): boolean {
  const labels = host.split(".").filter(Boolean);
  if (labels.length < 3) return false;
  if (EXT_SUBDOMAIN_LABELS.has(labels[0])) return true;
  const parent = labels[labels.length - 2];
  return STATIC_HOST_PARENT_LABELS.has(parent);
}

function hasAmbiguousExtensionSegment(segments: readonly string[]): boolean {
  return segments.some(
    (seg) =>
      AMBIGUOUS_EXT_SEGMENTS.has(seg) ||
      seg.split(/[-_]+/).some((token) => AMBIGUOUS_EXT_TOKENS.has(token)),
  );
}

function isForgeBranchPath(segments: readonly string[]): boolean {
  return (
    segments.length >= 5 &&
    (segments[2] === "src" || segments[2] === "raw") &&
    segments[3] === "branch"
  );
}

export function classifySourceBarRoute(raw: string): SourceBarRouteResult {
  const embedded = unwrapEmbeddedExtensionUrl(raw);
  const effectiveRaw = embedded ?? raw;
  const classified = classifyUrlInput(effectiveRaw);
  if (classified.kind !== "direct_link") {
    return { route: "invalid" };
  }
  const target = classified.url;
  if (/^rtmaga:\/\//i.test(target)) {
    return { route: "direct_content", url: target };
  }

  try {
    const normalized = target.startsWith("//")
      ? `https:${target}`
      : VALID_SCHEME_RE.test(target)
        ? target
        : `https://${target}`;
    const parsed = new URL(normalized);
    const host = parsed.hostname.toLowerCase();
    const lowerPath = parsed.pathname.toLowerCase();
    const filename = lowerPath.split("/").pop() ?? "";
    const segments = lowerPath.replace(/^\/+|\/+$/g, "").split("/").filter(Boolean);

    if (
      !lowerPath.endsWith(".pb.gz") &&
      (UNSUPPORTED_BINARY_SUFFIXES.some((ext) => lowerPath.endsWith(ext)) ||
        (lowerPath.endsWith(".gz") && !lowerPath.endsWith(".json.gz")))
    ) {
      return { route: "unsupported_binary_package", url: target };
    }

    const isDirectIndexName =
      filename.endsWith(".pb") ||
      filename.endsWith(".pb.gz") ||
      filename.endsWith(".min.json") ||
      filename.endsWith(".json") ||
      filename.endsWith(".json.gz") ||
      DIRECT_INDEX_FILENAMES.has(filename);
    const isTextCodeExt =
      filename.endsWith(".js") ||
      filename.endsWith(".mjs") ||
      filename.endsWith(".cjs");

    if (
      isDirectIndexName ||
      (isTextCodeExt &&
        (CODE_RAW_HOSTS.has(host) ||
          lowerPath.includes("/gh/") ||
          isForgeBranchPath(segments) ||
          (CODE_FORGE_HOSTS.has(host) &&
            (lowerPath.includes("/blob/") ||
              lowerPath.includes("/raw/") ||
              lowerPath.includes("/-/raw/")))))
    ) {
      return { route: "extension_candidate", url: target };
    }

    if (isForgeBranchPath(segments)) {
      return { route: "extension_candidate", url: target };
    }
    if (
      CODE_FORGE_HOSTS.has(host) &&
      segments.length >= 2 &&
      (segments.length === 2 ||
        segments[2] === "tree" ||
        segments[2] === "releases" ||
        segments[2] === "blob" ||
        segments[2] === "raw" ||
        segments[2] === "-")
    ) {
      return { route: "extension_candidate", url: target };
    }

    if (isStaticOrExtensionSubdomain(host) || hasAmbiguousExtensionSegment(segments)) {
      return { route: "ambiguous_web", url: target };
    }

    if (isLikelyDirectContentUrl(target)) {
      return { route: "direct_content", url: target };
    }
    return { route: "source_site", url: target };
  } catch {
    return { route: "invalid" };
  }
}
