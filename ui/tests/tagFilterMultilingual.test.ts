import assert from "node:assert/strict";
import test from "node:test";
import { sanitizeTagLabel, sanitizeTagList } from "../src/lib/tagSanitizer.ts";

test("preserves raw-language tags including 1-char CJK and long CJK labels", () => {
  assert.equal(sanitizeTagLabel("恋"), "恋");
  assert.equal(sanitizeTagLabel("鬼"), "鬼");
  assert.equal(
    sanitizeTagLabel("異世界転生ファンタジー学園ラブコメ"),
    "異世界転生ファンタジー学園ラブコメ"
  );
  assert.equal(sanitizeTagLabel("ギャグ"), "ギャグ");
  assert.equal(sanitizeTagLabel("판타지"), "판타지");
  assert.equal(sanitizeTagLabel("แฟนตาซี"), "แฟนตาซี");
  assert.equal(sanitizeTagLabel("Фэнтези"), "Фэнтези");
});

test("rejects gambling spam, URLs, and single Latin chars while keeping raw-language dedup", () => {
  assert.equal(sanitizeTagLabel("a"), null);
  assert.equal(sanitizeTagLabel("https://spam.invalid"), null);
  assert.equal(sanitizeTagLabel("Nhà cái uy tín"), null);
  assert.deepEqual(sanitizeTagList(["Action", "action", "アクション", "热血"]), [
    "Action",
    "アクション",
    "热血",
  ]);
});
