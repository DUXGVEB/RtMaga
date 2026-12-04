import assert from "node:assert/strict";
import fs from "node:fs";
import { registerHooks } from "node:module";
import path from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";

// Allow Node's native ESM TypeScript loader to resolve extensionless relative `.ts` imports
// (such as `import { FLEX_CARD_DICTIONARIES } from "./flexCard"` inside `i18n.ts`).
registerHooks({
  resolve(specifier, context, nextResolve) {
    try {
      return nextResolve(specifier, context);
    } catch (err) {
      if (specifier.startsWith(".") && context.parentURL && !specifier.endsWith(".ts")) {
        const parentPath = fileURLToPath(context.parentURL);
        const candidate = path.resolve(path.dirname(parentPath), `${specifier}.ts`);
        if (fs.existsSync(candidate)) {
          return { shortCircuit: true, url: pathToFileURL(candidate).href };
        }
      }
      throw err;
    }
  },
});

const i18nModule = await import("../src/lib/i18n.ts");
const {
  LANGUAGE_OPTIONS,
  getDict,
  localizeAccentPreset,
  localizeDohProfileLabel,
  localizeMangaStatus,
} = i18nModule;

const ALL_LANGS = LANGUAGE_OPTIONS.map((opt) => opt.code);

const VI_DIACRITICS_RE =
  /[àáạảãâầấậẩẫăằắặẳẵèéẹẻẽêềếệểễìíịỉĩòóọỏõôồốộổỗơờớợởỡùúụủũưừứựửữỳýỵỷỹđÀÁẠẢÃÂẦẤẬẨẪĂẰẮẶẲẴÈÉẸẺẼÊỀẾỆỂỄÌÍỊỈĨÒÓỌỎÕÔỒỐỘỔỖƠỜỚỢỞỠÙÚỤỦŨƯỪỨỰỬỮỲÝỴỶỸĐ]/;

const FORBIDDEN_UPSTREAM_BRAND_RE =
  /\b(tachiyomi|mihon|keiyoushi|komikku|kotatsu|aniyomi|suwayomi|paperback|aidoku|mangayomi|hakuneko|tachidesk|yokai)\b/i;

// Common leaked English UI words / mixed-language terms that MUST NOT appear in Vietnamese (`vi`).
const VI_ENGLISH_LEAK_RE =
  /(?<![A-Za-zÀ-ỹ])(tag|tags|filter|filters|reset|pop-?up|solid|radiant|drop shadow|share|copy|save|loading|error|cache|settings|wait-?free|locked|ongoing|completed|default|auto|manual|backup|restore|sync|debug|log|logs|proxy|chap|link|links|file|files|web|app|server|backend|random|flex|pixel|pixels|port|snap|camera|mature|mirror|metadata|offline|headless|token|cookie|issue|lite|double-?tap|no-?gap|local|delta|sqlite|adapter|canvas|manifest|profile id|gg dịch|tín dụng|động cơ dịch|kho nguồn)(?![A-Za-zÀ-ỹ])/i;

// Raw internal developer jargon that must not leak into user-facing English (`en`) strings.
const EN_DEV_JARGON_RE =
  /\b(payload|schema|manifest|heuristic|dom|ipc|slug|debounce|fallback|delta|atomically|transaction|visibility bucket|gg translate)\b/i;

function evaluateEntry(key: string, value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "function") {
    const fn = value as (...args: unknown[]) => string;
    try {
      const sample = fn("SampleTitle", "SampleMeta", 2, 1);
      assert.equal(typeof sample, "string", `Expected string result for function key "${key}"`);
      return sample;
    } catch {
      const numeric = fn(3, 5, 1, 2);
      assert.equal(typeof numeric, "string", `Expected string result for function key "${key}"`);
      return numeric;
    }
  }
  assert.fail(`Unexpected dictionary value type for "${key}": ${typeof value}`);
}

test("all 7 locales have identical key sets, matching value types, and zero empty strings", () => {
  const en = getDict("en") as unknown as Record<string, unknown>;
  const enKeys = Object.keys(en).sort();
  assert.ok(enKeys.length >= 400, `Expected full dictionary, found ${enKeys.length} keys`);

  for (const lang of ALL_LANGS) {
    const dict = getDict(lang) as unknown as Record<string, unknown>;
    const keys = Object.keys(dict).sort();
    assert.deepEqual(keys, enKeys, `Locale "${lang}" key set mismatch against "en"`);

    for (const key of enKeys) {
      assert.equal(
        typeof dict[key],
        typeof en[key],
        `Type mismatch for key "${key}" in locale "${lang}"`
      );
      const rendered = evaluateEntry(key, dict[key]);
      assert.ok(
        rendered.trim().length > 0,
        `Empty translation value for key "${key}" in locale "${lang}"`
      );
    }
  }
});

test("English locale (en) has zero Vietnamese diacritics and zero raw developer jargon", () => {
  const en = getDict("en") as unknown as Record<string, unknown>;
  const viLeaks: string[] = [];
  const jargonHits: string[] = [];

  for (const [key, val] of Object.entries(en)) {
    const text = evaluateEntry(key, val);
    if (VI_DIACRITICS_RE.test(text)) {
      viLeaks.push(`${key}: "${text}"`);
    }
    const jm = text.match(EN_DEV_JARGON_RE);
    if (jm) {
      jargonHits.push(`${key} (${jm[0]}): "${text}"`);
    }
  }

  assert.deepEqual(viLeaks, [], `Vietnamese diacritics leaked into "en":\n${viLeaks.join("\n")}`);
  assert.deepEqual(jargonHits, [], `Developer jargon found in "en":\n${jargonHits.join("\n")}`);
});

test("Vietnamese locale (vi) has 100% locale purity with zero leaked English UI words", () => {
  const vi = getDict("vi") as unknown as Record<string, unknown>;
  const leaks: string[] = [];

  for (const [key, val] of Object.entries(vi)) {
    const text = evaluateEntry(key, val);
    const match = text.match(VI_ENGLISH_LEAK_RE);
    if (match) {
      leaks.push(`${key} [${match[0]}]: "${text}"`);
    }
  }

  assert.deepEqual(leaks, [], `Mixed-language/English UI leaks found in "vi":\n${leaks.join("\n")}`);
});

test("Vietnamese locale enforces standardized consistent terminology", () => {
  const vi = getDict("vi");
  assert.equal(vi.sourcesFilterThisSiteBtn, "Lọc theo thẻ");
  assert.equal(vi.extRepositoriesHeading, "Kho tiện ích");
  assert.equal(vi.extAddRepoBtn, "Thêm kho tiện ích");
  assert.equal(vi.extInstallBtn, "Cài đặt tiện ích mở rộng");
  assert.equal(vi.clearCache, "Xóa bộ nhớ đệm");
  assert.equal(vi.readingNotifOpenPopupAction, "Mở cửa sổ nổi");
  assert.equal(vi.readingNotifPrivacyLabel, "Chế độ riêng tư");
  assert.equal(vi.resetSectionBtn, "Đặt lại");
  assert.equal(vi.flexCardCopyBtn, "Sao chép vào bộ nhớ tạm");
  assert.equal(vi.chapterAccessFree, "Miễn phí");
  assert.equal(vi.chapterAccessWaitFree, "Chờ miễn phí");
  assert.equal(vi.chapterAccessLocked, "Đã khóa");
  assert.equal(vi.flexCardBgSolid, "Màu đơn sắc");
  assert.equal(vi.flexCardBgRadiant, "Chuyển sắc rạng rỡ");
  assert.equal(vi.flexCardDropShadowToggle, "Đổ bóng");
  assert.equal(vi.mangaStatusOngoing, "Đang tiến hành");
  assert.equal(vi.mangaStatusCompleted, "Đã hoàn thành");
});

test("zero forbidden upstream extension brand names appear across all 7 locales and i18n source", () => {
  for (const lang of ALL_LANGS) {
    const dict = getDict(lang) as unknown as Record<string, unknown>;
    for (const [key, val] of Object.entries(dict)) {
      const text = evaluateEntry(key, val);
      const match = text.match(FORBIDDEN_UPSTREAM_BRAND_RE);
      assert.equal(
        match,
        null,
        `Forbidden upstream brand "${match?.[0]}" found in locale "${lang}" key "${key}": "${text}"`
      );
    }
  }

  const i18nSource = fs.readFileSync(
    new URL("../src/lib/i18n.ts", import.meta.url),
    "utf8"
  );
  const srcMatch = i18nSource.match(FORBIDDEN_UPSTREAM_BRAND_RE);
  assert.equal(
    srcMatch,
    null,
    `Forbidden upstream brand "${srcMatch?.[0]}" found in ui/src/lib/i18n.ts source`
  );
});

test("localization helpers standardize manga status, accent presets, and DoH profiles in en & vi", () => {
  const en = getDict("en");
  const vi = getDict("vi");

  assert.equal(localizeMangaStatus("ongoing", vi), "Đang tiến hành");
  assert.equal(localizeMangaStatus("Completed", vi), "Đã hoàn thành");
  assert.equal(localizeMangaStatus("hiatus", vi), "Tạm ngưng");
  assert.equal(localizeMangaStatus("cancelled", vi), "Đã hủy");
  assert.equal(localizeMangaStatus("ongoing", en), "Ongoing");
  assert.equal(localizeMangaStatus("completed", en), "Completed");
  assert.equal(localizeMangaStatus(null, vi), null);

  assert.equal(localizeAccentPreset("Crimson", "vi"), "Đỏ thẫm");
  assert.equal(localizeAccentPreset("Crimson", "en"), "Crimson");

  assert.equal(
    localizeDohProfileLabel("cloudflare", "default", "Default (1.1.1.1)", vi),
    "Mặc định (1.1.1.1)"
  );
  assert.equal(
    localizeDohProfileLabel("quad9", "malware", "Malware Blocking (Recommended)", vi),
    "Chặn mã độc (Khuyên dùng)"
  );
  assert.equal(
    localizeDohProfileLabel("adguard", "adblock", "Ad & Tracker Blocking", en),
    "Ad & Tracker Blocking"
  );
});

test("zh/ja/ru/ko/th locales provide localized V5-V10 dictionaries without falling back to English", () => {
  const en = getDict("en");
  const sentinelKeys = [
    "browseTitle", // V5
    "accentColorTitle", // V6
    "sourcesPageTitle", // V7
    "landscapeAutoSpreadLabel", // V8
    "rtmagaBackupExportBtn", // V9
    "randomMangaSpinBtn", // V10
  ] as const;

  for (const lang of ["zh", "ja", "ru", "ko", "th"] as const) {
    const dict = getDict(lang);
    for (const key of sentinelKeys) {
      assert.notEqual(
        dict[key],
        en[key],
        `Locale "${lang}" key "${key}" unexpectedly fell back to English ("${en[key]}")`
      );
    }
  }
});
