import assert from "node:assert/strict";
import test from "node:test";
import {
  CLICK_SUPPRESS_WINDOW_MS,
  exceedsTouchSlop,
  PRESS_CONFIRM_DELAY_MS,
  TOUCH_SLOP_PX,
  TouchDisambiguationTracker,
} from "../src/lib/touchGuard.ts";

test("deliberate tap within touch slop allows responsive click even before confirmation timer", () => {
  const tracker = new TouchDisambiguationTracker<string>();
  const press = tracker.beginPress(1, "touch", "btn-a", 100, 200);
  assert.equal(press.confirmed, false);

  assert.equal(tracker.movePress(1, 104, 205, 1020), false);
  const res = tracker.endPress(1, 104, 205, false, 1030);
  assert.deepEqual(res, { allowClick: true, target: "btn-a" });
  assert.equal(tracker.shouldSuppressClick("btn-a", 1035, 1), false);
});

test("held deliberate tap confirms after PRESS_CONFIRM_DELAY_MS without cancelling click", () => {
  assert.ok(PRESS_CONFIRM_DELAY_MS >= 30 && PRESS_CONFIRM_DELAY_MS <= 100);
  const tracker = new TouchDisambiguationTracker<string>();
  tracker.beginPress(2, "touch", "btn-hold", 50, 80);
  assert.equal(tracker.confirmPress(2), true);
  assert.equal(tracker.getActive()?.confirmed, true);

  const res = tracker.endPress(2, 52, 81, false, 1200);
  assert.deepEqual(res, { allowClick: true, target: "btn-hold" });
  assert.equal(tracker.shouldSuppressClick("btn-hold", 1210, 1), false);
});

test("swipe exceeding touch slop cancels press confirmation and suppresses click", () => {
  const tracker = new TouchDisambiguationTracker<string>();
  tracker.beginPress(3, "touch", "btn-scroll", 100, 300);

  assert.equal(exceedsTouchSlop(100, 300, 100, 300 + TOUCH_SLOP_PX + 1), true);
  assert.equal(tracker.movePress(3, 100, 300 + TOUCH_SLOP_PX + 2, 2020), true);
  assert.equal(tracker.confirmPress(3), false);

  const res = tracker.endPress(3, 100, 340, false, 2050);
  assert.deepEqual(res, { allowClick: false, target: "btn-scroll" });
  assert.equal(tracker.shouldSuppressClick("btn-scroll", 2060, 1), true);

  tracker.beginPress(4, "touch", "btn-scroll", 100, 300);
  tracker.endPress(4, 100, 300, false, 2200);
  assert.equal(tracker.shouldSuppressClick("btn-scroll", 2205, 1), false);
});

test("scroll event mid-press and pointercancel suppress accidental click while keyboard detail=0 always passes", () => {
  const tracker = new TouchDisambiguationTracker<string>();
  tracker.beginPress(5, "touch", "btn-list", 10, 20);
  assert.equal(tracker.notifyScroll(3010), true);
  assert.equal(tracker.shouldSuppressClick("btn-list", 3020, 1), true);

  tracker.beginPress(6, "touch", "btn-list", 10, 20);
  tracker.endPress(6, 10, 20, true, 4000);
  assert.equal(tracker.shouldSuppressClick("btn-list", 4010, 0), false);

  tracker.beginPress(7, "touch", "btn-list", 10, 20);
  tracker.endPress(7, 10, 20, true, 5000);
  assert.equal(
    tracker.shouldSuppressClick("btn-list", 5000 + CLICK_SUPPRESS_WINDOW_MS + 10, 1),
    false
  );
});

test("data-no-touch-guard targets are never suppressed by prior scroll cancellation", async () => {
  const mod = await import("../src/lib/touchGuard.ts");
  assert.equal(typeof mod.isTouchGuardExempt, "function");
  assert.equal(typeof mod.shouldSuppressDocumentClick, "function");

  const tracker = new TouchDisambiguationTracker<object>();
  const cardBtn = {};
  tracker.beginPress(8, "touch", cardBtn, 100, 300);
  tracker.movePress(8, 100, 340, 6000);
  tracker.endPress(8, 100, 340, false, 6020);

  const exemptTarget = {
    closest(selector: string) {
      return selector.includes("data-no-touch-guard") ? exemptTarget : null;
    },
  };
  assert.equal(mod.isTouchGuardExempt(exemptTarget), true);
  assert.equal(
    mod.shouldSuppressDocumentClick(exemptTarget, null, tracker, 6100, 1),
    false
  );
  assert.equal(
    mod.shouldSuppressDocumentClick(null, cardBtn, tracker, 6120, 1),
    true
  );
});

test("scroll on unrelated background container does not cancel press on overlay control", async () => {
  const mod = await import("../src/lib/touchGuard.ts");
  const switchBtn = { id: "switch" };
  const overlayContainer = {
    contains: (node: unknown) => node === switchBtn,
  };
  const backgroundReaderScroll = {
    contains: () => false,
  };
  assert.equal(mod.shouldScrollCancelPress(backgroundReaderScroll, switchBtn), false);
  assert.equal(mod.shouldScrollCancelPress(overlayContainer, switchBtn), true);
});
