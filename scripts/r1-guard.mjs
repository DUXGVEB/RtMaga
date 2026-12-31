#!/usr/bin/env node

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, "..");
const RATING_SOURCES_REL_PATH = "crates/mangacore/src/url_manga/rating_sources.rs";

const ALLOWED_TEXT_EXTENSIONS = new Set([
  ".rs",
  ".ts",
  ".js",
  ".mjs",
  ".cjs",
  ".svelte",
  ".kt",
  ".java",
  ".cpp",
  ".c",
  ".h",
  ".hpp",
  ".py",
  ".ps1",
  ".sh",
  ".json",
  ".toml",
  ".yml",
  ".yaml",
  ".xml",
  ".properties",
  ".gradle",
  ".kts",
  ".sql",
  ".css",
  ".html",
  ".md",
  ".txt",
  ".pro",
]);

const SKIPPED_PATH_PREFIXES = [
  "graphify-out/",
  "target/",
  "node_modules/",
  "ui/node_modules/",
  "ui/dist/",
  ".agents/",
  ".claude/",
  ".gemini/",
  ".specify/",
  ".git/",
];

const SKIPPED_FILENAMES = new Set([
  "Cargo.lock",
  "package-lock.json",
  "yarn.lock",
  "pnpm-lock.yaml",
]);

const KNOWN_TLDS = new Set([
  "com",
  "net",
  "org",
  "io",
  "co",
  "vn",
  "jp",
  "kr",
  "cn",
  "tw",
  "hk",
  "to",
  "me",
  "cc",
  "xyz",
  "top",
  "site",
  "app",
  "dev",
  "info",
  "tv",
  "club",
  "moe",
  "one",
  "gg",
  "live",
  "us",
  "uk",
  "de",
  "fr",
  "ru",
  "id",
  "th",
  "es",
  "br",
  "in",
  "it",
  "pl",
  "nl",
  "se",
  "ch",
  "ca",
  "au",
  "nz",
  "ph",
  "my",
  "sg",
  "biz",
  "pro",
  "fun",
  "online",
  "store",
  "tech",
  "space",
  "wiki",
  "wtf",
  "sh",
  "la",
  "sx",
  "su",
  "cx",
  "is",
  "se",
  "ai",
  "so",
  "im",
  "ws",
  "ac",
  "pw",
  "icu",
  "vip",
  "ink",
  "art",
  "red",
  "blue",
  "page",
  "link",
  "world",
  "zone",
  "cloud",
  "digital",
  "media",
  "news",
  "press",
  "today",
  "click",
  "lat",
  "cfd",
  "sbs",
  "lol",
  "invalid",
  "test",
  "example",
]);

const FILE_EXT_TLDS = new Set([
  "rs",
  "ts",
  "js",
  "mjs",
  "cjs",
  "kt",
  "kts",
  "py",
  "sh",
  "ps1",
  "md",
  "txt",
  "json",
  "toml",
  "yml",
  "yaml",
  "xml",
  "html",
  "css",
  "scss",
  "sql",
  "svg",
  "png",
  "jpg",
  "jpeg",
  "webp",
  "avif",
  "gif",
  "ico",
  "pdf",
  "zip",
  "rar",
  "tar",
  "gz",
  "cbz",
  "cbr",
  "apk",
  "aab",
  "jar",
  "so",
  "exe",
  "msi",
  "dll",
  "onnx",
  "gguf",
  "lock",
  "svelte",
  "gradle",
  "properties",
  "pro",
]);

const URL_RE = /\bhttps?:\/\/([^\s"'`<>()[\]{}\\/,;]+)/giu;
const BARE_HOST_RE =
  /(?<![A-Za-z0-9_@/.$-])((?:xn--[a-z0-9-]{2,63}|[\p{L}\p{N}](?:[\p{L}\p{N}-]{0,61}[\p{L}\p{N}])?)(?:\.(?:xn--[a-z0-9-]{2,63}|[\p{L}\p{N}](?:[\p{L}\p{N}-]{0,61}[\p{L}\p{N}])?))*\.(?:xn--[a-z0-9-]{2,63}|[a-z]{2,16}))(?![A-Za-z0-9_-])/giu;

const LOG_MACRO_RE = /\b(?:tracing::|log::)?(?:info|warn|error|debug|trace|println|eprintln)!\s*\(([\s\S]{0,600}?)\)\s*;/g;
const SENSITIVE_LOG_IDENT_RE =
  /(?:[%,?]\s*|\b)(url|final_url|candidate_url|effective_url|target_url|chapter_url|manga_url|page_url|uri|cookie|cookies|token|authorization|api_key|apikey|password|secret)\b/i;
const SAFE_LOG_WRAP_RE = /\b(?:log_domain|redact_url_for_diagnostics|redact_error_for_log|redact_sensitive|redact_secrets)\s*\(/;

const TAURI_CMD_RE = /#\[tauri::command[^\]]*\]\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([a-zA-Z0-9_]+)\s*\(([\s\S]{0,1200}?)\)\s*(?:->\s*([^{;]+))?/g;
const FORBIDDEN_IPC_TYPE_RE = /\bRecipe[A-Za-z0-9_]*\b/;

export function sha256Prefix(value, salt = "") {
  return createHash("sha256")
    .update(salt ? `${salt}:${value}` : value)
    .digest("hex")
    .slice(0, 12);
}

export function sha256Full(value, salt = "") {
  return createHash("sha256")
    .update(salt ? `${salt}:${value}` : value)
    .digest("hex");
}

export function extractLoadedRatingHosts(
  ratingSourcesPath = path.join(REPO_ROOT, RATING_SOURCES_REL_PATH)
) {
  const hosts = new Set();
  if (!existsSync(ratingSourcesPath)) return hosts;
  const content = readFileSync(ratingSourcesPath, "utf8");
  URL_RE.lastIndex = 0;
  let m;
  while ((m = URL_RE.exec(content)) !== null) {
    const rawAuthority = m[1];
    const rawNoPort = rawAuthority.split(":")[0];
    if (!rawNoPort.includes(".") && rawNoPort.toLowerCase() !== "localhost") continue;
    if (rawNoPort.includes("{") || rawNoPort.includes("}") || rawNoPort.includes("...")) continue;
    const host = normalizeHostname(rawAuthority);
    if (host) hosts.add(host);
  }
  return hosts;
}

export function loadAllowlist(
  allowlistPath = path.join(REPO_ROOT, "tools", "r1-allowlist.json"),
  ratingSourcesPath = path.join(REPO_ROOT, RATING_SOURCES_REL_PATH)
) {
  const raw = JSON.parse(readFileSync(allowlistPath, "utf8"));
  if (raw.schema_version !== 1) {
    throw new Error(`Unsupported allowlist schema_version: ${String(raw.schema_version)}`);
  }
  const declaredRatingHosts = new Set((raw.rating_hosts ?? []).map((h) => h.toLowerCase()));
  const loadedRatingHosts = extractLoadedRatingHosts(ratingSourcesPath);
  const ratingHosts = new Set(
    [...declaredRatingHosts].filter((host) => loadedRatingHosts.has(host))
  );
  const scopedHosts = new Map();
  for (const [relPath, hosts] of Object.entries(raw.scoped_test_hosts ?? {})) {
    scopedHosts.set(
      relPath.replace(/\\/g, "/"),
      new Set((hosts ?? []).map((h) => h.toLowerCase()))
    );
  }
  const frozenLogExemptions = new Map();
  for (const [relPath, patterns] of Object.entries(raw.frozen_log_lint_exemptions ?? {})) {
    frozenLogExemptions.set(
      relPath.replace(/\\/g, "/"),
      new Set((patterns ?? []).map((p) => String(p).trim()))
    );
  }
  return {
    exact: new Set((raw.exact_hosts ?? []).map((h) => h.toLowerCase())),
    ratingHosts,
    declaredRatingHosts,
    loadedRatingHosts,
    scopedHosts,
    frozenLogExemptions,
    suffixes: (raw.suffix_hosts ?? []).map((s) => s.toLowerCase()),
    ignoredPrefixes: new Set((raw.ignored_code_prefixes ?? []).map((p) => p.toLowerCase())),
  };
}

export function validateRatingHostsSync(allowlist) {
  const findings = [];
  const declared = allowlist.declaredRatingHosts ?? new Set();
  const loaded = allowlist.loadedRatingHosts ?? new Set();
  for (const host of declared) {
    if (!loaded.has(host)) {
      findings.push({
        file: "tools/r1-allowlist.json",
        line: 1,
        rule: "r1-rating-sync",
        hash: sha256Prefix(`unloaded:${host}`),
      });
    }
  }
  for (const host of loaded) {
    if (!declared.has(host)) {
      findings.push({
        file: RATING_SOURCES_REL_PATH,
        line: 1,
        rule: "r1-rating-sync",
        hash: sha256Prefix(`undeclared:${host}`),
      });
    }
  }
  return findings;
}

export function loadDenylist(denylistPath = path.join(REPO_ROOT, "tools", "r1-denylist.sha256")) {
  let salt = "rtmaga-r1-guard-v1";
  const hashes = new Set();
  const rawTokens = new Set();

  if (existsSync(denylistPath)) {
    const lines = readFileSync(denylistPath, "utf8").split(/\r?\n/);
    for (const rawLine of lines) {
      const line = rawLine.trim();
      if (!line || line.startsWith("#")) continue;
      if (line.startsWith("salt:")) {
        salt = line.slice(5).trim();
      } else if (/^[a-f0-9]{64}$/i.test(line)) {
        hashes.add(line.toLowerCase());
      }
    }
  }

  const externalPath = process.env.RTMAGA_R1_DENYLIST;
  if (externalPath && existsSync(externalPath)) {
    const lines = readFileSync(externalPath, "utf8").split(/\r?\n/);
    for (const rawLine of lines) {
      const line = rawLine.trim().toLowerCase();
      if (!line || line.startsWith("#")) continue;
      if (/^[a-f0-9]{64}$/i.test(line)) {
        hashes.add(line);
      } else {
        rawTokens.add(line);
      }
    }
  }

  return { salt, hashes, rawTokens };
}

export function normalizeHostname(rawHost) {
  let cleaned = rawHost.trim().replace(/^[([{<]+|[)\]}>.,;:'"]+$/g, "");
  const atIdx = cleaned.lastIndexOf("@");
  if (atIdx !== -1) cleaned = cleaned.slice(atIdx + 1);
  if (!cleaned.startsWith("[")) {
    const colonIdx = cleaned.indexOf(":");
    if (colonIdx !== -1) cleaned = cleaned.slice(0, colonIdx);
  }
  cleaned = cleaned.replace(/\.+$/, "");
  if (!cleaned) return null;
  try {
    const parsed = new URL(`http://${cleaned}`);
    return parsed.hostname.toLowerCase();
  } catch {
    return null;
  }
}

export function isAllowlistedHost(host, allowlist, relPath = "") {
  if (!host) return true;
  if (allowlist.exact.has(host)) return true;
  if (allowlist.ratingHosts?.has(host)) return true;
  if (relPath && allowlist.scopedHosts) {
    const normPath = relPath.replace(/\\/g, "/");
    if (allowlist.scopedHosts.get(normPath)?.has(host)) return true;
  }
  for (const suffix of allowlist.suffixes) {
    if (host.endsWith(suffix)) return true;
  }
  if (/^\d{1,3}(?:\.\d{1,3}){3}$/.test(host)) {
    const octets = host.split(".").map(Number);
    return (
      octets[0] === 0 ||
      octets[0] === 10 ||
      octets[0] === 127 ||
      (octets[0] === 100 && octets[1] >= 64 && octets[1] <= 127) ||
      (octets[0] === 172 && octets[1] >= 16 && octets[1] <= 31) ||
      (octets[0] === 192 && octets[1] === 168)
    );
  }
  if (host === "[::1]" || host === "::1") return true;
  return false;
}

export function matchesDenylist(token, denylist) {
  if (!token) return false;
  const lower = token.toLowerCase();
  if (denylist.rawTokens.has(lower)) return true;
  if (denylist.hashes.size > 0) {
    const h = sha256Full(lower, denylist.salt);
    if (denylist.hashes.has(h)) return true;
    const labels = lower.split(".");
    for (const label of labels) {
      if (label.length >= 3 && denylist.hashes.has(sha256Full(label, denylist.salt))) {
        return true;
      }
    }
  }
  return false;
}

function isLikelyCodeIdentifier(rawCandidate, normalizedHost, allowlist) {
  const parts = normalizedHost.split(".");
  if (parts.length < 2) return true;
  const tld = parts[parts.length - 1];
  const first = parts[0];

  if (parts.every((p) => /^\d+$/.test(p))) return true;
  if (FILE_EXT_TLDS.has(tld) && !KNOWN_TLDS.has(tld)) return true;
  if (!KNOWN_TLDS.has(tld) && !tld.startsWith("xn--")) return true;

  if (
    rawCandidate.startsWith("com.rtmaga.") ||
    rawCandidate.startsWith("androidx.") ||
    rawCandidate.startsWith("android.") ||
    rawCandidate.startsWith("java.") ||
    rawCandidate.startsWith("javax.") ||
    rawCandidate.startsWith("kotlin.") ||
    rawCandidate.startsWith("kotlinx.") ||
    rawCandidate.startsWith("org.json.") ||
    rawCandidate.startsWith("org.junit.") ||
    rawCandidate.startsWith("org.gradle.") ||
    rawCandidate.startsWith("org.xmlpull.") ||
    rawCandidate.startsWith("org.w3c.") ||
    rawCandidate.startsWith("app.tauri.") ||
    rawCandidate.startsWith("io.ktor.")
  ) {
    return true;
  }

  const rawParts = rawCandidate.split(".");
  if (rawParts.some((p) => /[a-z][A-Z]/.test(p) || p.includes("_"))) {
    return true;
  }

  const AMBIGUOUS_CODE_TLDS = new Set([
    "to",
    "in",
    "is",
    "id",
    "io",
    "me",
    "at",
    "by",
    "so",
    "us",
    "uk",
    "de",
    "fr",
    "es",
    "it",
    "nl",
    "pl",
    "ru",
    "th",
    "tr",
    "la",
    "sh",
    "sx",
    "ac",
    "im",
    "ws",
    "cc",
    "co",
    "tv",
    "gg",
    "ai",
    "ch",
    "ca",
    "au",
    "nz",
    "ph",
    "my",
    "sg",
    "se",
    "su",
    "cx",
    "pw",
    "top",
    "app",
    "dev",
    "one",
    "red",
    "art",
    "ink",
    "fun",
    "pro",
    "vip",
    "run",
    "new",
    "now",
    "bio",
    "day",
    "box",
    "bot",
    "zip",
    "mov",
    "pub",
    "foo",
    "bar",
    "cat",
    "dog",
    "map",
    "set",
    "get",
    "put",
    "del",
    "add",
    "sub",
    "mul",
    "div",
    "mod",
    "min",
    "max",
    "len",
    "end",
    "ref",
    "key",
    "val",
    "idx",
    "pos",
    "dir",
    "row",
    "col",
    "tag",
    "src",
    "dst",
    "buf",
    "msg",
    "err",
    "res",
    "req",
    "hdr",
    "cfg",
    "env",
    "opt",
    "arg",
    "ctx",
    "fmt",
    "log",
    "net",
    "org",
    "com",
    "info",
    "site",
    "live",
    "page",
    "link",
    "news",
    "zone",
    "data",
    "name",
    "type",
    "code",
    "text",
    "body",
    "head",
    "host",
    "path",
    "port",
    "mode",
    "kind",
    "size",
    "time",
    "date",
    "list",
    "item",
    "card",
    "view",
    "menu",
    "form",
    "sort",
    "next",
    "prev",
    "last",
    "open",
    "read",
    "save",
    "load",
    "sync",
    "push",
    "pull",
    "send",
    "recv",
    "bind",
    "drop",
    "lock",
    "wait",
    "stop",
    "play",
    "show",
    "hide",
    "edit",
    "copy",
    "move",
    "find",
    "seek",
    "peek",
    "skip",
    "take",
    "trim",
    "join",
    "fill",
    "sort",
    "hash",
    "sign",
    "salt",
    "blob",
    "file",
    "root",
    "base",
    "home",
    "main",
    "core",
    "user",
    "auth",
    "pass",
    "seed",
    "pool",
    "task",
    "work",
    "loop",
    "step",
    "rule",
    "tier",
    "flag",
    "meta",
    "spec",
    "test",
    "mock",
    "stub",
    "noop",
    "void",
    "null",
    "true",
    "none",
    "some",
    "self",
    "this",
    "super",
    "click",
    "press",
    "focus",
    "blur",
    "hover",
    "touch",
    "drag",
    "scroll",
    "resize",
    "input",
    "change",
    "submit",
    "select",
    "cancel",
    "close",
    "error",
    "ready",
    "start",
    "state",
    "store",
    "cache",
    "proxy",
    "theme",
    "style",
    "class",
    "title",
    "label",
    "badge",
    "cover",
    "image",
    "media",
    "audio",
    "video",
    "frame",
    "layer",
    "panel",
    "modal",
    "sheet",
    "toast",
    "popup",
    "table",
    "index",
    "query",
    "param",
    "route",
    "stack",
    "queue",
    "graph",
    "nodes",
    "edges",
    "count",
    "total",
    "limit",
    "depth",
    "width",
    "scale",
    "alpha",
    "color",
    "value",
    "field",
    "entry",
    "group",
    "order",
    "score",
    "level",
    "stage",
    "phase",
    "round",
    "probe",
    "guard",
    "check",
    "audit",
    "build",
    "clean",
    "debug",
    "trace",
    "print",
    "write",
    "parse",
    "fetch",
    "split",
    "merge",
    "clone",
    "match",
    "patch",
    "reset",
    "clear",
    "flush",
    "drain",
    "spawn",
    "abort",
    "yield",
    "sleep",
    "retry",
    "delay",
    "allow",
    "block",
    "prune",
    "sweep",
    "evict",
    "cloud",
    "world",
    "store",
    "today",
    "online",
    "digital",
  ]);

  if (parts.length === 2 && allowlist.ignoredPrefixes.has(first)) {
    return true;
  }

  const STRONG_BARE_TLDS = new Set([
    "com",
    "net",
    "org",
    "vn",
    "jp",
    "kr",
    "cn",
    "tw",
    "hk",
    "xyz",
    "moe",
    "club",
    "biz",
    "icu",
    "cfd",
    "sbs",
    "lat",
    "wtf",
    "invalid",
  ]);
  if (!STRONG_BARE_TLDS.has(tld) && !tld.startsWith("xn--")) {
    if (AMBIGUOUS_CODE_TLDS.has(tld)) return true;
  }

  if (parts.length === 2 && first.length <= 2) return true;

  return false;
}

export function scanLineForHostViolations(line, lineNumber, relPath, allowlist, denylist) {
  const findings = [];
  const seenOnLine = new Set();

  URL_RE.lastIndex = 0;
  let m;
  while ((m = URL_RE.exec(line)) !== null) {
    const rawAuthority = m[1];
    const rawNoPort = rawAuthority.split(":")[0];
    if (!rawNoPort.includes(".") && rawNoPort.toLowerCase() !== "localhost") continue;
    if (rawNoPort.includes("{") || rawNoPort.includes("}") || rawNoPort.includes("...")) continue;
    const host = normalizeHostname(rawAuthority);
    if (!host) continue;
    const denied = matchesDenylist(host, denylist);
    const allowed = !denied && isAllowlistedHost(host, allowlist, relPath);
    if (!allowed) {
      const key = `${lineNumber}:${host}`;
      if (!seenOnLine.has(key)) {
        seenOnLine.add(key);
        findings.push({
          file: relPath,
          line: lineNumber,
          rule: denied ? "r1-denylist" : "r1-url",
          hash: sha256Prefix(host),
        });
      }
    }
  }

  BARE_HOST_RE.lastIndex = 0;
  while ((m = BARE_HOST_RE.exec(line)) !== null) {
    const rawHost = m[1];
    const before = line.slice(Math.max(0, m.index - 3), m.index);
    if (before.endsWith("://")) continue;
    const charBefore = m.index > 0 ? line[m.index - 1] : "";
    if (charBefore === ".") continue;
    const charAfter = line[m.index + rawHost.length] ?? "";
    if (charAfter === "(" || charAfter === ".") continue;

    const host = normalizeHostname(rawHost);
    if (!host) continue;

    const denied = matchesDenylist(host, denylist);
    if (denied) {
      const key = `${lineNumber}:${host}`;
      if (!seenOnLine.has(key)) {
        seenOnLine.add(key);
        findings.push({
          file: relPath,
          line: lineNumber,
          rule: "r1-denylist",
          hash: sha256Prefix(host),
        });
      }
      continue;
    }

    if (isLikelyCodeIdentifier(rawHost, host, allowlist)) continue;
    if (isAllowlistedHost(host, allowlist, relPath)) continue;

    const key = `${lineNumber}:${host}`;
    if (!seenOnLine.has(key)) {
      seenOnLine.add(key);
      findings.push({
        file: relPath,
        line: lineNumber,
        rule: "r1-host",
        hash: sha256Prefix(host),
      });
    }
  }

  return findings;
}

export function scanRustLogLint(content, relPath, allowlist = null) {
  if (!relPath.endsWith(".rs")) return [];
  const findings = [];
  const normPath = relPath.replace(/\\/g, "/");
  const exemptions = allowlist?.frozenLogExemptions?.get(normPath);
  LOG_MACRO_RE.lastIndex = 0;
  let m;
  while ((m = LOG_MACRO_RE.exec(content)) !== null) {
    const args = m[1];
    if (SAFE_LOG_WRAP_RE.test(args)) continue;
    if (exemptions?.has(args.trim())) continue;
    const withoutStrings = args.replace(/"(?:\\.|[^"\\])*"/g, '""');
    if (SENSITIVE_LOG_IDENT_RE.test(withoutStrings)) {
      const lineNumber = content.slice(0, m.index).split(/\r?\n/).length;
      findings.push({
        file: relPath,
        line: lineNumber,
        rule: "log-lint",
        hash: sha256Prefix(`${relPath}:${lineNumber}`),
      });
    }
  }
  return findings;
}

export function scanRustIpcLint(content, relPath) {
  if (!relPath.endsWith(".rs")) return [];
  const findings = [];
  TAURI_CMD_RE.lastIndex = 0;
  let m;
  while ((m = TAURI_CMD_RE.exec(content)) !== null) {
    const sig = `${m[2] ?? ""} ${m[3] ?? ""}`;
    if (FORBIDDEN_IPC_TYPE_RE.test(sig)) {
      const lineNumber = content.slice(0, m.index).split(/\r?\n/).length;
      findings.push({
        file: relPath,
        line: lineNumber,
        rule: "ipc-lint",
        hash: sha256Prefix(m[1]),
      });
    }
  }
  return findings;
}

export function scanSignaturesJson(content, relPath, allowlist, denylist) {
  if (!relPath.endsWith("signatures.v1.json") && !relPath.endsWith("signatures.json")) {
    return [];
  }
  const findings = [];
  let parsed;
  try {
    parsed = JSON.parse(content);
  } catch {
    findings.push({
      file: relPath,
      line: 1,
      rule: "signatures-schema",
      hash: sha256Prefix("invalid-json"),
    });
    return findings;
  }

  if (typeof parsed.schema_version !== "number" || !Array.isArray(parsed.signatures)) {
    findings.push({
      file: relPath,
      line: 1,
      rule: "signatures-schema",
      hash: sha256Prefix("missing-root-fields"),
    });
    return findings;
  }

  const NEUTRAL_ID_RE = /^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z0-9_]+$/;
  for (let i = 0; i < parsed.signatures.length; i += 1) {
    const entry = parsed.signatures[i];
    const id = typeof entry?.id === "string" ? entry.id : "";
    if (!NEUTRAL_ID_RE.test(id) || matchesDenylist(id, denylist)) {
      findings.push({
        file: relPath,
        line: i + 1,
        rule: "signatures-id",
        hash: sha256Prefix(id || `idx:${i}`),
      });
    }
    const serialized = JSON.stringify(entry);
    if (/https?:\/\//i.test(serialized)) {
      findings.push({
        file: relPath,
        line: i + 1,
        rule: "signatures-abs-url",
        hash: sha256Prefix(`entry:${i}`),
      });
    }
    const hostHits = scanLineForHostViolations(serialized, i + 1, relPath, allowlist, denylist);
    for (const hit of hostHits) {
      findings.push({ ...hit, rule: "signatures-host" });
    }
  }
  return findings;
}

export function shouldScanPath(relPath) {
  const norm = relPath.replace(/\\/g, "/");
  for (const prefix of SKIPPED_PATH_PREFIXES) {
    if (norm.startsWith(prefix)) return false;
  }
  const base = path.basename(norm);
  if (SKIPPED_FILENAMES.has(base)) return false;
  if (norm === "tools/r1-allowlist.json" || norm === "tools/r1-denylist.sha256") return false;
  if (norm === "scripts/r1-guard.mjs") return false;
  const ext = path.extname(base).toLowerCase();
  if (ALLOWED_TEXT_EXTENSIONS.has(ext)) return true;
  if (base === "pre-commit" || base === "Makefile" || base === "Dockerfile") return true;
  return false;
}

export function scanFileContent(content, relPath, allowlist, denylist, options = {}) {
  const findings = [];
  const lines = content.split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    findings.push(...scanLineForHostViolations(lines[i], i + 1, relPath, allowlist, denylist));
  }
  if (options.logLint !== false) {
    findings.push(...scanRustLogLint(content, relPath, allowlist));
  }
  if (options.ipcLint !== false) {
    findings.push(...scanRustIpcLint(content, relPath));
  }
  if (options.signaturesLint !== false) {
    findings.push(...scanSignaturesJson(content, relPath, allowlist, denylist));
  }
  return findings;
}

export function formatFinding(finding) {
  return `${finding.file}:${finding.line}:${finding.rule}:${finding.hash}`;
}

function listTrackedFiles() {
  const out = execFileSync("git", ["ls-files", "-z"], {
    cwd: REPO_ROOT,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
  });
  return out.split("\0").filter(Boolean);
}

function getDiffAddedLines({ staged = false, base = null }) {
  const args = ["diff", "--unified=0", "--no-color"];
  if (staged) {
    args.push("--cached");
  } else if (base) {
    args.push(`${base}...HEAD`);
  }
  const out = execFileSync("git", args, {
    cwd: REPO_ROOT,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
  });
  const byFile = new Map();
  let currentFile = null;
  let currentLine = 0;
  for (const rawLine of out.split(/\r?\n/)) {
    if (rawLine.startsWith("+++ b/")) {
      currentFile = rawLine.slice(6).trim();
      if (!byFile.has(currentFile)) byFile.set(currentFile, []);
    } else if (rawLine.startsWith("@@ ")) {
      const m = /\+(\d+)/.exec(rawLine);
      currentLine = m ? Number.parseInt(m[1], 10) : 0;
    } else if (rawLine.startsWith("+") && !rawLine.startsWith("+++")) {
      if (currentFile) {
        byFile.get(currentFile).push({ line: currentLine, text: rawLine.slice(1) });
      }
      currentLine += 1;
    }
  }
  return byFile;
}

function parseArgs(argv) {
  const opts = {
    mode: "full",
    enforce: false,
    enforceLogLint: false,
    enforceIpcLint: true,
    staged: false,
    base: null,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--mode" && argv[i + 1]) {
      opts.mode = argv[++i];
    } else if (arg === "--enforce") {
      opts.enforce = true;
    } else if (arg === "--report-only") {
      opts.enforce = false;
    } else if (arg === "--enforce-log-lint") {
      opts.enforceLogLint = true;
    } else if (arg === "--no-enforce-ipc-lint") {
      opts.enforceIpcLint = false;
    } else if (arg === "--staged") {
      opts.staged = true;
    } else if (arg === "--base" && argv[i + 1]) {
      opts.base = argv[++i];
    }
  }
  return opts;
}

function main() {
  const startedAt = Date.now();
  const opts = parseArgs(process.argv.slice(2));
  const allowlist = loadAllowlist();
  const denylist = loadDenylist();
  const findings = [];

  if (opts.mode === "diff") {
    const added = getDiffAddedLines({ staged: opts.staged, base: opts.base });
    for (const [relPath, entries] of added.entries()) {
      if (!shouldScanPath(relPath)) continue;
      for (const entry of entries) {
        findings.push(
          ...scanLineForHostViolations(entry.text, entry.line, relPath, allowlist, denylist)
        );
      }
      const abs = path.join(REPO_ROOT, relPath);
      if (existsSync(abs)) {
        const content = readFileSync(abs, "utf8");
        const addedSet = new Set(entries.map((e) => e.line));
        for (const f of scanRustLogLint(content, relPath, allowlist)) {
          if (addedSet.has(f.line)) findings.push(f);
        }
        for (const f of scanRustIpcLint(content, relPath)) {
          if (addedSet.has(f.line)) findings.push(f);
        }
        findings.push(...scanSignaturesJson(content, relPath, allowlist, denylist));
      }
    }
  } else {
    findings.push(...validateRatingHostsSync(allowlist));
    const files = listTrackedFiles();
    for (const relPath of files) {
      if (!shouldScanPath(relPath)) continue;
      const abs = path.join(REPO_ROOT, relPath);
      if (!existsSync(abs)) continue;
      const content = readFileSync(abs, "utf8");
      findings.push(...scanFileContent(content, relPath, allowlist, denylist));
    }
  }

  const r1Findings = findings.filter((f) => f.rule.startsWith("r1-") || f.rule.startsWith("signatures-"));
  const logFindings = findings.filter((f) => f.rule === "log-lint");
  const ipcFindings = findings.filter((f) => f.rule === "ipc-lint");

  for (const f of findings) {
    process.stdout.write(`${formatFinding(f)}\n`);
  }

  const elapsedMs = Date.now() - startedAt;
  process.stderr.write(
    `r1-guard(${opts.mode}): r1=${r1Findings.length} log=${logFindings.length} ipc=${ipcFindings.length} elapsed=${elapsedMs}ms\n`
  );

  const failed =
    (opts.enforce && r1Findings.length > 0) ||
    (opts.enforceLogLint && logFindings.length > 0) ||
    (opts.enforceIpcLint && ipcFindings.length > 0);

  process.exit(failed ? 1 : 0);
}

const isDirectRun =
  process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url;

if (isDirectRun) {
  main();
}
