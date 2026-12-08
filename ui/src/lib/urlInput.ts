export type ClassifiedUrlInput =
  | { kind: "direct_link"; url: string }
  | { kind: "malformed_url"; raw: string }
  | { kind: "keyword"; query: string };

const INVISIBLE_CHARS_RE = /[\u200B-\u200D\uFEFF\u2060]/g;
const EMBEDDED_URL_RE = /(?:https?|rtmaga):\/\/[^\s<>"'`]+/i;
const VALID_SCHEME_RE = /^(?:https?|rtmaga):\/\//i;
const PROTOCOL_RELATIVE_RE = /^\/\/[^\s/]+\.[^\s]+$/i;
const PROTOCOL_RELATIVE_PREFIX_RE = /^\/\/[^\s/]+\.[^\s/]*/i;
const MALFORMED_SCHEME_RE =
  /^(?:[a-z][a-z0-9+.-]*:\/\/|https?\/\/[^\s]+|https?:(?:\/(?!\/)|[^\s/]))/i;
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
  "webtoon",
  "manhwa",
  "manhua",
  "truyen-tranh",
  "truyen",
  "truyen-moi",
  "truyen-full",
  "truyen-hot",
  "xep-hang",
  "latest",
  "latest-updates",
  "updates",
  "popular",
  "trending",
  "ranking",
  "rankings",
  "browse",
  "catalog",
  "directory",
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
]);

const CATALOG_PREFIX_SEGMENTS: ReadonlySet<string> = new Set([
  "search",
  "tim-kiem",
  "category",
  "categories",
  "genre",
  "genres",
  "tag",
  "tags",
  "the-loai",
  "danh-sach",
  "danh-muc",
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
  return out;
}

function unwrapForPrefixCheck(raw: string): string {
  const direct = unwrapPairedDelimiters(raw);
  if (direct !== raw) return direct;
  const trimmedEnd = raw.replace(/[,;.!?]+$/, "").trim();
  const afterPunct = unwrapPairedDelimiters(trimmedEnd);
  return afterPunct !== trimmedEnd ? afterPunct : direct;
}

function trimTrailingProsePunctuation(url: string): string {
  let out = url.trim();
  while (out.length > 0) {
    const last = out[out.length - 1];
    if (last === "," || last === ";" || last === "." || last === "!") {
      out = out.slice(0, -1);
      continue;
    }
    if (last === "?") {
      const firstQ = out.indexOf("?");
      if (firstQ !== -1 && /^\?+$/.test(out.slice(firstQ))) {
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

function cleanDirectUrl(raw: string): string {
  let out = raw.trim();
  while (out.length > 0) {
    const before = out;
    out = unwrapPairedDelimiters(out);
    out = trimTrailingProsePunctuation(out);
    if (out === before) break;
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

function hasValidSchemeWithHost(candidate: string): boolean {
  const match = VALID_SCHEME_RE.exec(candidate);
  if (!match) return false;
  const rest = candidate.slice(match[0].length);
  if (!rest) return false;
  let splitIdx = rest.length;
  for (const sep of ["/", "?", "#"]) {
    const idx = rest.indexOf(sep);
    if (idx !== -1 && idx < splitIdx) {
      splitIdx = idx;
    }
  }
  const authority = rest.slice(0, splitIdx);
  return authority.length > 0 && !/\s/.test(authority);
}

function closingDelimiterFor(open: string): string | null {
  switch (open) {
    case "<":
      return ">";
    case "(":
      return ")";
    case "[":
      return "]";
    case '"':
      return '"';
    case "'":
      return "'";
    default:
      return null;
  }
}

function startsWithUrlLikePrefix(candidate: string): boolean {
  if (
    VALID_SCHEME_RE.test(candidate) ||
    MALFORMED_SCHEME_RE.test(candidate) ||
    PROTOCOL_RELATIVE_PREFIX_RE.test(candidate)
  ) {
    return true;
  }
  const firstToken = candidate.split(/\s/, 1)[0] ?? "";
  return firstToken.includes("/") && isValidBareDomainUrl(firstToken);
}

/**
 * Extracts a direct `http://`, `https://`, or `rtmaga://` URL from raw clipboard or Android
 * Share Sheet text (for example `"One Piece - https://example.com/manga/one-piece"`).
 * Never truncates an input that begins with a URL and contains internal whitespace.
 */
export function extractSharedUrl(raw: string): string | null {
  const cleaned = stripInvisibleChars(raw).trim();
  if (!cleaned) return null;

  const unwrapped = unwrapForPrefixCheck(cleaned);
  if (!unwrapped) return null;

  const hasWhitespace = /\s/.test(unwrapped);
  if (hasWhitespace && startsWithUrlLikePrefix(unwrapped)) {
    return null;
  }

  const match = EMBEDDED_URL_RE.exec(unwrapped);
  if (!match?.[0]) return null;

  if (hasWhitespace) {
    if (match.index === 0) {
      return null;
    }
    const prefix = unwrapped.slice(0, match.index).trim();
    if (/^[<("'[]+$/.test(prefix)) {
      const open = prefix[prefix.length - 1];
      const expectedClose = closingDelimiterFor(open);
      const afterMatch = unwrapped.slice(match.index + match[0].length);
      const closedByMatch =
        expectedClose !== null &&
        (expectedClose === ")" || expectedClose === "]"
          ? countChar(match[0], expectedClose) > countChar(match[0], open)
          : afterMatch.startsWith(expectedClose));
      if (!closedByMatch) {
        return null;
      }
    }
  }

  const candidate = cleanDirectUrl(match[0]);
  if (candidate.length > 0 && hasValidSchemeWithHost(candidate)) {
    return candidate;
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

/**
 * Classifies user input from Home `LinkInput` or Sources search bar into a direct link,
 * malformed URL (which should show `INVALID_URL` diagnostics instead of silent keyword search),
 * or plain keyword query.
 */
export function classifyUrlInput(raw: string): ClassifiedUrlInput {
  const cleaned = stripInvisibleChars(raw).trim();
  if (!cleaned) {
    return { kind: "keyword", query: "" };
  }

  const unwrapped = unwrapForPrefixCheck(cleaned);

  if (/\s/.test(unwrapped)) {
    if (startsWithUrlLikePrefix(unwrapped)) {
      return { kind: "malformed_url", raw: unwrapped };
    }
    const embedded = extractSharedUrl(unwrapped);
    if (embedded) {
      return { kind: "direct_link", url: embedded };
    }
    return { kind: "keyword", query: cleaned };
  }

  const candidate = cleanDirectUrl(unwrapped);

  if (VALID_SCHEME_RE.test(candidate)) {
    if (hasValidSchemeWithHost(candidate)) {
      return { kind: "direct_link", url: candidate };
    }
    return { kind: "malformed_url", raw: unwrapped };
  }
  if (PROTOCOL_RELATIVE_RE.test(candidate)) {
    return { kind: "direct_link", url: candidate };
  }
  if (MALFORMED_SCHEME_RE.test(candidate) || PROTOCOL_RELATIVE_PREFIX_RE.test(candidate)) {
    return { kind: "malformed_url", raw: candidate };
  }
  if (isValidBareDomainUrl(candidate)) {
    return { kind: "direct_link", url: candidate };
  }

  return { kind: "keyword", query: cleaned };
}

/**
 * Convenience predicate returning `true` when `raw` represents a direct URL (including
 * Android share text containing a URL, wrapped URLs, protocol-relative URLs, ports, IDN,
 * or query/hash bare domains).
 */
export function isLikelyDirectLink(raw: string): boolean {
  return classifyUrlInput(raw).kind === "direct_link";
}

/**
 * Returns `true` when a direct link points to a specific manga detail page, chapter page,
 * or `rtmaga://` deep link rather than a website homepage, search, or catalog directory.
 */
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

    for (const [k, v] of parsed.searchParams.entries()) {
      if (v.trim() && SEARCH_QUERY_KEYS.has(k.toLowerCase())) {
        return false;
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
    if (CATALOG_PREFIX_SEGMENTS.has(segments[0])) {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}
