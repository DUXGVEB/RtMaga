import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const UI_ROOT = resolve(import.meta.dirname, "..");

test("top bar liquid filter never rotates hue or inverts colors and defines dark tint", () => {
  const css = readFileSync(resolve(UI_ROOT, "src/app.css"), "utf8");
  const filterMatch = css.match(/--liquid-topbar-filter\s*:\s*([^;]+);/);
  assert.ok(filterMatch, "expected --liquid-topbar-filter declaration");
  assert.doesNotMatch(filterMatch[1], /hue-rotate\s*\(/i);
  assert.doesNotMatch(filterMatch[1], /invert\s*\(/i);
  assert.match(css, /:root\[data-theme="dark"\][\s\S]*?--liquid-topbar-tint\s*:/);
  const headerBlock = css.match(/\.app-header-bar\s*\{([\s\S]*?)\}/);
  assert.ok(headerBlock, "expected .app-header-bar rule");
  assert.match(headerBlock[1], /box-shadow\s*:\s*var\(--liquid-topbar-shadow\)/);
});

test("AI translation settings gate engine-specific panels and collapse advanced options", () => {
  const svelte = readFileSync(
    resolve(UI_ROOT, "src/lib/components/settings/SettingsReaderView.svelte"),
    "utf8"
  );
  assert.match(svelte, /let aiAdvancedOpen = \$state\(false\);/);
  assert.match(svelte, /\{#if ai\.engine === "local_nmt"\}[\s\S]*?<LocalNmtPackPicker/);
  assert.match(svelte, /\{:else if ai\.engine === "local_slm"\}[\s\S]*?slmEndpointDraft/);
  assert.match(svelte, /<CollapsiblePanel[\s\S]*?open=\{aiAdvancedOpen\}/);
});

test("diagnostics grouping collapses identical entries and client error gate throttles repeats", async () => {
  const mod = await import("../src/lib/diagnosticsGrouping.ts");
  const sample = Array.from({ length: 100 }, (_, idx) => ({
    id: 100 - idx,
    createdAt: 1_700_000_100 - idx,
    level: "error",
    category: "ui_error",
    message: "Uncaught Error: svelte.dev",
    detail: null,
    source: null,
    chapterUrl: null,
    stackTrace: null,
    failedUrl: null,
    resolvedUrl: null,
    httpStatus: null,
    adapter: null,
    parsingStage: null,
    apiError: null,
  }));
  sample.push({
    id: 101,
    createdAt: 1_700_000_000,
    level: "warn",
    category: "network",
    message: "Request timed out",
    detail: null,
    source: "example.com",
    chapterUrl: null,
    stackTrace: null,
    failedUrl: null,
    resolvedUrl: null,
    httpStatus: 504,
    adapter: null,
    parsingStage: null,
    apiError: null,
  });

  const grouped = mod.groupDiagnosticLogs(sample);
  assert.equal(grouped.length, 2);
  assert.equal(grouped[0].count, 100);
  assert.equal(grouped[0].entry.id, 100);
  assert.equal(grouped[0].latestAt, 1_700_000_100);
  assert.equal(grouped[1].count, 1);
  assert.equal(grouped[1].entry.message, "Request timed out");
  assert.deepEqual(mod.groupDiagnosticLogs([]), []);

  const allow = mod.createClientErrorGate(60_000, 1500, 4);
  assert.equal(allow("ui_error", "same msg", 10_000), true);
  assert.equal(allow("ui_error", "other msg", 10_500), false);
  assert.equal(allow("ui_error", "same msg", 20_000), false);
  assert.equal(allow("ui_error", "other msg", 20_000), true);
  assert.equal(allow("ui_error", "same msg", 70_001), true);
  assert.equal(allow("ui_error", "k3", 72_000), true);
  assert.equal(allow("ui_error", "k4", 74_000), true);
  assert.equal(allow("ui_error", "k5", 76_000), true);
  assert.equal(allow("ui_error", "k6", 78_000), true);
});
