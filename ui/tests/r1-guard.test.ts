import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { execFileSync } from "node:child_process";
import path from "node:path";
import {
  extractLoadedRatingHosts,
  formatFinding,
  loadAllowlist,
  scanFileContent,
  scanLineForHostViolations,
  scanRustIpcLint,
  scanRustLogLint,
  scanSignaturesJson,
  sha256Full,
  validateRatingHostsSync,
} from "../../scripts/r1-guard.mjs";

const allowlist = loadAllowlist();
const emptyDenylist = { salt: "test-salt", hashes: new Set<string>(), rawTokens: new Set<string>() };

describe("r1-guard synthetic violation detection (12 violation classes)", () => {
  const syntheticHost = ["alpha", "synth", "reader", ".com"].join("");
  const syntheticIdn = ["\u4f8b\u3048", "\u30de\u30f3\u30ac", ".jp"].join("");
  const syntheticPuny = ["xn--", "r8jz45g", ".jp"].join("");
  const cases: Array<[string, string, string]> = [
    ["1. bare host", `const h = "${syntheticHost}";`, "src/a.ts"],
    ["2. full URL", `const u = "https://${syntheticHost}/series/1";`, "src/b.rs"],
    ["3. Unicode IDN host", `const idn = "https://${syntheticIdn}/read";`, "src/c.rs"],
    ["4. punycode host", `const p = "${syntheticPuny}";`, "src/d.rs"],
    ["5. comment URL", ["// see https://", "sub.", syntheticHost, "/path"].join(""), "src/e.rs"],
    ["6. JSON literal", `{"endpoint": "https://${syntheticHost}/api"}`, "config/sample.json"],
    ["7. i18n entry", `export const s = { label: "${syntheticHost}" };`, "ui/src/lib/i18n.ts"],
    ["8. test fixture", `let url = "https://${syntheticHost}/ch/1";`, "tests/fixture.rs"],
    ["9. gradle file", `maven { url = uri("https://${syntheticHost}/repo") }`, "build.gradle.kts"],
    ["10. manifest file", `<data android:host="${syntheticHost}" />`, "AndroidManifest.xml"],
    ["11. CI workflow", `run: curl https://${syntheticHost}/health`, ".github/workflows/ci.yml"],
    ["12. markdown doc", `Reference [portal](https://${syntheticHost})`, "docs/README.md"],
  ];

  it("catches 12/12 synthetic violations and never leaks offending string in formatted output", () => {
    for (const [label, line, file] of cases) {
      const hits = scanLineForHostViolations(line, 7, file, allowlist, emptyDenylist);
      assert.ok(hits.length >= 1, `expected violation for ${label}`);
      for (const hit of hits) {
        const formatted = formatFinding(hit);
        assert.match(formatted, /^.+:7:r1-(url|host|denylist):[a-f0-9]{12}$/);
        assert.ok(
          !formatted.toLowerCase().includes(syntheticHost),
          `formatted output must never leak offending host (${label}): ${formatted}`
        );
        assert.ok(
          !formatted.includes("xn--r8jz45g"),
          `formatted output must never leak punycode (${label}): ${formatted}`
        );
      }
    }
  });

  it("passes 10/10 allowlisted technical hosts and reserved domains", () => {
    const allowedCases: Array<[string, string]> = [
      ["localhost", `const u = "http://localhost:8080/page";`],
      ["loopback IP", `const u = "http://127.0.0.1:4321/api";`],
      ["emulator host IP", `const u = "http://10.0.2.2:9000/mock";`],
      ["RFC reserved .invalid", `const u = "https://mock-site.invalid/series/1";`],
      ["RFC example.com", `const u = "https://cdn.example.com/p01.jpg";`],
      ["W3C standard", `xmlns="http://www.w3.org/2000/svg"`],
      ["Android schema", `xmlns:android="http://schemas.android.com/apk/res/android"`],
      ["Rust crates registry", `https://crates.io/crates/serde`],
      ["DoH resolver", `https://cloudflare-dns.com/dns-query`],
      ["Code property access", `const v = state.url.toString(); const p = item.id;`],
    ];

    for (const [label, line] of allowedCases) {
      const hits = scanLineForHostViolations(line, 1, "src/clean.rs", allowlist, emptyDenylist);
      assert.equal(hits.length, 0, `unexpected violation for allowlisted ${label}: ${JSON.stringify(hits)}`);
    }
  });

  it("enforces salted SHA-256 denylist even on .invalid hosts", () => {
    const salt = "unit-salt";
    const blocked = "secret-denied.invalid";
    const denylist = {
      salt,
      hashes: new Set([sha256Full(blocked, salt)]),
      rawTokens: new Set<string>(),
    };
    const hits = scanLineForHostViolations(`https://${blocked}/x`, 3, "src/x.rs", allowlist, denylist);
    assert.equal(hits.length, 1);
    assert.equal(hits[0].rule, "r1-denylist");
    assert.ok(!formatFinding(hits[0]).includes(blocked));
  });

  it("detects log-lint violations and allows redacted/log_domain calls", () => {
    const bad = `fn f(final_url: &Url) { debug!(%final_url, "fetched"); }`;
    const good = `fn f(final_url: &Url) { debug!(domain = %log_domain(final_url), "fetched"); }`;
    assert.equal(scanRustLogLint(bad, "src/http.rs").length, 1);
    assert.equal(scanRustLogLint(good, "src/http.rs").length, 0);
  });

  it("detects ipc-lint Recipe* exposure in #[tauri::command] signatures", () => {
    const bad = `#[tauri::command]\npub(crate) async fn leak() -> Result<RecipeEntry, AppError> { todo!() }`;
    const good = `#[tauri::command]\npub(crate) async fn forget_learned_data(source_id: Option<String>) -> Result<(), AppError> { Ok(()) }`;
    assert.equal(scanRustIpcLint(bad, "src-tauri/src/commands.rs").length, 1);
    assert.equal(scanRustIpcLint(good, "src-tauri/src/commands.rs").length, 0);
  });

  it("validates signatures.v1.json schema and rejects non-neutral IDs or absolute URLs", () => {
    const valid = JSON.stringify({
      schema_version: 1,
      signatures: [{ id: "layout.card_grid.a", kind: "catalog", patterns: { dom: [".grid"] } }],
    });
    const badHost = ["evil", "-", "reader", ".com"].join("");
    const bad = JSON.stringify({
      schema_version: 1,
      signatures: [{ id: "badId", kind: "catalog", patterns: { url: `https://${badHost}/x` } }],
    });
    assert.equal(scanSignaturesJson(valid, "assets/signatures.v1.json", allowlist, emptyDenylist).length, 0);
    assert.ok(scanSignaturesJson(bad, "assets/signatures.v1.json", allowlist, emptyDenylist).length >= 2);
  });

  it("completes full repository report scan in under 10 seconds", () => {
    const root = path.resolve(import.meta.dirname, "../..");
    const start = Date.now();
    execFileSync("node", ["scripts/r1-guard.mjs", "--mode", "full", "--report-only"], {
      cwd: root,
      stdio: "pipe",
    });
    const elapsed = Date.now() - start;
    assert.ok(elapsed < 10_000, `full scan took ${elapsed}ms, expected < 10000ms`);
  });

  it("scans multi-line file content cleanly", () => {
    const content = `// safe\nconst ok = "https://example.com/a";\n`;
    const hits = scanFileContent(content, "src/ok.ts", allowlist, emptyDenylist);
    assert.equal(hits.length, 0);
  });

  it("enforces Android allowBackup=false and full exclusion rules in manifest (A1)", async () => {
    const { readFileSync, existsSync } = await import("node:fs");
    const root = path.resolve(import.meta.dirname, "../..");
    const manifestPath = path.join(root, "src-tauri/gen/android/app/src/main/AndroidManifest.xml");
    const manifest = readFileSync(manifestPath, "utf8");
    assert.match(manifest, /android:allowBackup="false"/);
    assert.match(manifest, /android:fullBackupContent="@xml\/backup_rules"/);
    assert.match(manifest, /android:dataExtractionRules="@xml\/data_extraction_rules"/);
    assert.ok(existsSync(path.join(root, "src-tauri/gen/android/app/src/main/res/xml/backup_rules.xml")));
    assert.ok(existsSync(path.join(root, "src-tauri/gen/android/app/src/main/res/xml/data_extraction_rules.xml")));
  });

  it("validates embedded crates/mangacore/assets/signatures.v1.json with zero violations (A12)", async () => {
    const { readFileSync } = await import("node:fs");
    const root = path.resolve(import.meta.dirname, "../..");
    const rel = "crates/mangacore/assets/signatures.v1.json";
    const content = readFileSync(path.join(root, rel), "utf8");
    const hits = scanFileContent(content, rel, allowlist, emptyDenylist);
    assert.equal(hits.length, 0, `expected 0 violations in signatures.v1.json, got: ${JSON.stringify(hits)}`);
  });

  it("allows only rating hosts loaded in rating_sources.rs and rejects unloaded rating or comic hosts", () => {
    const loaded = extractLoadedRatingHosts();
    assert.ok(loaded.size >= 4, `expected loaded rating hosts, got ${loaded.size}`);
    assert.deepEqual(validateRatingHostsSync(allowlist), []);

    for (const host of loaded) {
      const hits = scanLineForHostViolations(
        `const u = "https://${host}/manga/1";`,
        1,
        "crates/mangacore/src/url_manga/rating_sources.rs",
        allowlist,
        emptyDenylist
      );
      assert.equal(hits.length, 0, `loaded rating host should be allowed: ${host}`);
    }

    const rejectedHosts = [
      ["unloaded", "-", "rating", ".org"].join(""),
      ["other", "-", "score", ".net"].join(""),
      ["a", ".", "com"].join(""),
    ];
    for (const host of rejectedHosts) {
      const hits = scanLineForHostViolations(
        `const u = "https://${host}/manga/1";`,
        1,
        "src/clean.rs",
        allowlist,
        emptyDenylist
      );
      assert.ok(hits.length >= 1, `unloaded host must be rejected: ${host}`);
    }

    const driftedHost = ["unloaded", "-", "rating", ".org"].join("");
    const driftedAllowlist = {
      ...allowlist,
      declaredRatingHosts: new Set([...allowlist.declaredRatingHosts, driftedHost]),
    };
    const syncFindings = validateRatingHostsSync(driftedAllowlist);
    assert.equal(syncFindings.length, 1);
    assert.equal(syncFindings[0].rule, "r1-rating-sync");
  });
});
