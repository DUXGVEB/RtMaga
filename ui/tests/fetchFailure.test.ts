import test from "node:test";
import assert from "node:assert/strict";
import {
  FETCH_FAILURE_PREFIX,
  FetchFailureQueueController,
  failureToDialogVariant,
  parseFetchFailure,
  parseSourceAuthFailure,
  resolveNetworkBlockedCopy,
  selectHighestFetchFailure,
  type FetchFailure,
} from "../src/lib/fetchFailureModel.ts";
import { FETCH_FAILURE_STRINGS, FETCH_FAILURE_STRINGS_EN } from "../src/lib/fetchFailureStrings.ts";
import { WebViewTranslateBridge } from "../src/lib/webviewTranslateBridge.ts";
import type { PageRenderJson } from "../src/lib/types.ts";

test("FetchFailure priority strictly follows NetworkBlocked > Challenge > CanvasProtected > MetadataMissing > Other", () => {
  const other: FetchFailure = {
    kind: "other",
    url: "https://site.example/c1",
    host: "site.example",
    detail: "err",
    is_offline: false,
    is_timeout: false,
    webview_unavailable: false,
  };
  const meta: FetchFailure = {
    kind: "metadataMissing",
    url: "https://site.example/c1",
    host: "site.example",
    title: "Title",
  };
  const canvas: FetchFailure = {
    kind: "canvasProtected",
    url: "https://site.example/c1",
    host: "site.example",
    signals: ["large_canvas"],
  };
  const challenge: FetchFailure = {
    kind: "challenge",
    url: "https://site.example/c1",
    host: "site.example",
    status: 403,
    markers: ["cf-turnstile"],
  };
  const net: FetchFailure = {
    kind: "networkBlocked",
    url: "https://site.example/c1",
    host: "site.example",
    reason: "dnsBlocked",
  };

  assert.equal(selectHighestFetchFailure([other, canvas, challenge])?.kind, "challenge");
  assert.equal(selectHighestFetchFailure([other, meta, canvas])?.kind, "canvasProtected");
  assert.equal(selectHighestFetchFailure([challenge, net, canvas])?.kind, "networkBlocked");
});

test("Group 1 dialog copy covers DNS guide, VPN/WARP fallback, and other Private DNS switch", () => {
  const dnsOff = resolveNetworkBlockedCopy({
    kind: "networkBlocked",
    url: "https://blocked.example/ch/1",
    host: "blocked.example",
    reason: "dnsBlocked",
    already_recommended_dns: false,
    other_private_dns: null,
  });
  assert.equal(dnsOff.body, FETCH_FAILURE_STRINGS.networkBlockedDnsGuide);
  assert.ok(dnsOff.body.includes("HyperOS"));
  assert.ok(dnsOff.body.includes("one.one.one.one"));
  assert.ok(dnsOff.body.includes("dns.google"));
  assert.equal(dnsOff.needsVpn, false);

  const sniBlocked = resolveNetworkBlockedCopy({
    kind: "networkBlocked",
    url: "https://blocked.example/ch/1",
    host: "blocked.example",
    reason: "sniOrIpBlocked",
    already_recommended_dns: true,
  });
  assert.equal(sniBlocked.body, FETCH_FAILURE_STRINGS.networkBlockedVpnNeeded);
  assert.ok(sniBlocked.body.includes("VPN"));
  assert.equal(sniBlocked.needsVpn, true);

  const otherDns = resolveNetworkBlockedCopy({
    kind: "networkBlocked",
    url: "https://blocked.example/ch/1",
    host: "blocked.example",
    reason: "dnsBlocked",
    already_recommended_dns: false,
    other_private_dns: "dns.provider.example",
  });
  assert.ok(otherDns.body.includes("dns.provider.example"));
  assert.ok(otherDns.body.includes("one.one.one.one"));
  assert.ok(otherDns.body.includes("dns.google"));
});

test("Envelope parsing distinguishes offline, timeout, and WebView errors from ISP block", () => {
  const offlineRaw =
    FETCH_FAILURE_PREFIX +
    JSON.stringify({
      kind: "other",
      url: "https://reader.example/1",
      host: "reader.example",
      detail: "ERR_INTERNET_DISCONNECTED",
      is_offline: true,
      is_timeout: false,
      webview_unavailable: false,
    });
  const parsedOffline = parseFetchFailure({ message: offlineRaw });
  assert.ok(parsedOffline);
  assert.equal(failureToDialogVariant(parsedOffline), "offline");

  const timeoutRaw =
    FETCH_FAILURE_PREFIX +
    JSON.stringify({
      kind: "other",
      url: "https://reader.example/1",
      host: "reader.example",
      detail: "timed out",
      is_offline: false,
      is_timeout: true,
      webview_unavailable: false,
    });
  const parsedTimeout = parseFetchFailure(timeoutRaw);
  assert.ok(parsedTimeout);
  assert.equal(failureToDialogVariant(parsedTimeout), "timeout");

  const wvRaw =
    FETCH_FAILURE_PREFIX +
    JSON.stringify({
      kind: "other",
      url: "https://reader.example/1",
      host: "reader.example",
      detail: "WEBVIEW_UNAVAILABLE",
      is_offline: false,
      is_timeout: false,
      webview_unavailable: true,
    });
  const parsedWv = parseFetchFailure(wvRaw);
  assert.ok(parsedWv);
  assert.equal(failureToDialogVariant(parsedWv), "webviewUnavailable");
});

test("Dialog queue enforces single active modal, once-per-host ISP dedupe, cancel suppression, and one-shot foreground retry", () => {
  const ctrl = new FetchFailureQueueController();
  const netFailure: FetchFailure = {
    kind: "networkBlocked",
    url: "https://host-a.example/ch/1",
    host: "host-a.example",
    reason: "dnsBlocked",
  };
  const chFailure: FetchFailure = {
    kind: "challenge",
    url: "https://host-b.example/ch/1",
    host: "host-b.example",
    status: 403,
    markers: ["cf-turnstile"],
  };

  const first = ctrl.enqueue(netFailure, netFailure.url);
  assert.ok(first);
  assert.equal(ctrl.active?.variant, "networkBlocked");
  assert.equal(ctrl.pendingCount, 0);

  const second = ctrl.enqueue(chFailure, chFailure.url);
  assert.ok(second);
  assert.equal(ctrl.active?.variant, "networkBlocked");
  assert.equal(ctrl.pendingCount, 1);

  const dupHost = ctrl.enqueue(
    { ...netFailure, url: "https://host-a.example/ch/2" },
    "https://host-a.example/ch/2"
  );
  assert.equal(dupHost, null);

  let retried = 0;
  ctrl.armForegroundRetry(() => {
    retried += 1;
  });
  ctrl.consumeForegroundRetry()?.();
  ctrl.consumeForegroundRetry()?.();
  assert.equal(retried, 1);

  ctrl.dismissActive(true);
  assert.equal(ctrl.active?.variant, "challenge");
  assert.equal(ctrl.isUrlCancelled("https://host-a.example/ch/1"), true);

  assert.equal(ctrl.enqueue(netFailure, netFailure.url), null);

  ctrl.dismissActive(true);
  assert.equal(ctrl.active, null);
  assert.equal(ctrl.enqueue(chFailure, chFailure.url), null);

  const explicit = ctrl.enqueue(chFailure, chFailure.url, undefined, { explicitRetry: true });
  assert.ok(explicit);
  assert.equal(ctrl.active?.variant, "challenge");
});

test("Challenge confirmation breaks captcha loop and transitions to browser fallback after Yes retry fails", () => {
  const ctrl = new FetchFailureQueueController();
  const baseTime = 1_700_000_000_000;
  const challenge: FetchFailure = {
    kind: "challenge",
    url: "https://www.reader.example/manga/ch-1",
    host: "www.reader.example",
    status: 403,
    markers: ["cf-turnstile"],
  };

  const first = ctrl.enqueue(challenge, challenge.url, undefined, { nowMs: baseTime });
  assert.equal(first?.variant, "challenge");

  ctrl.replaceActiveVariant("challengeConfirm", {
    finalUrl: "https://reader.example/manga/ch-1",
    userAgent: "AndroidWebView/1.0",
    expiresInSecs: 7200,
  });
  assert.equal(ctrl.active?.variant, "challengeConfirm");
  assert.equal(ctrl.active?.challengeMeta?.finalUrl, "https://reader.example/manga/ch-1");

  ctrl.replaceActiveVariant("challenge");
  assert.equal(ctrl.hasConfirmedChallengeAttempt(challenge.url, challenge.host, baseTime + 1000), false);

  ctrl.markChallengeConfirmedAttempt(challenge.url, challenge.host, baseTime + 2000);
  ctrl.retryActive();
  assert.equal(ctrl.active, null);

  const second = ctrl.enqueue(
    {
      ...challenge,
      url: "https://reader.example/manga/ch-1",
      host: "reader.example",
    },
    "https://reader.example/manga/ch-1",
    undefined,
    { explicitRetry: true, nowMs: baseTime + 5000 }
  );
  assert.equal(second?.variant, "challengeUnbypassable");
  assert.ok(
    FETCH_FAILURE_STRINGS.challengeUnbypassableBody(second?.url ?? "").includes(
      "https://reader.example/manga/ch-1"
    )
  );

  ctrl.dismissActive(false);
  assert.equal(ctrl.hasConfirmedChallengeAttempt(challenge.url, challenge.host, baseTime + 6000), false);
});

test("resolveNetworkBlockedCopy localizes to English when lang is en", () => {
  const enCopy = resolveNetworkBlockedCopy(
    {
      kind: "networkBlocked",
      url: "https://blocked.example/ch/1",
      host: "blocked.example",
      reason: "sniOrIpBlocked",
      already_recommended_dns: false,
    },
    "en"
  );
  assert.equal(enCopy.needsVpn, true);
  assert.ok(enCopy.title.includes("Connection blocked"));
  assert.ok(enCopy.body.includes("WARP"));
  assert.ok(!enCopy.title.includes("Trang bị"));
});

function sampleRenderJson(layerCount: number): PageRenderJson {
  return {
    v: 1,
    pageHash: "abcd1234",
    engine: "google_translate",
    srcLang: "ja",
    targetLang: "vi",
    w: 1080,
    h: 1920,
    partial: false,
    fallbackUsed: false,
    layers: Array.from({ length: layerCount }, (_, idx) => ({
      id: idx + 1,
      mask: { x: 0.1, y: 0.1, w: 0.2, h: 0.1, rx: 0.01, fill: "#FFFFFF", feather: 0 },
      textBox: { x: 0.1, y: 0.1, w: 0.2, h: 0.1 },
      lines: ["Xin chào"],
      fontPx: 18,
      lineHeight: 1.2,
      align: "center",
      color: "#111111",
      stroke: "#FFFFFF",
      strokePx: 2,
      original: "こんにちは",
      translated: "Xin chào",
    })),
  };
}

test("WebViewTranslateBridge translates capture and updates overlay with serialized render JSON", async () => {
  const updates: Array<{
    sessionId: string;
    seq: number;
    renderJson: string | null;
    statusText: string;
    errorText: string | null;
  }> = [];
  const bridge = new WebViewTranslateBridge({
    translateSnapshot: async () => sampleRenderJson(2),
    cancelTranslate: async () => {},
    updateOverlay: async (sessionId, seq, renderJson, statusText, errorText) => {
      updates.push({ sessionId, seq, renderJson, statusText, errorText });
    },
    formatError: (err) => String(err),
    statusNoText: () => "No text",
    statusDone: (count) => `AI · ${count}`,
    statusReady: () => "AI Translate",
  });

  await bridge.handleCapture({
    sessionId: "wvtr-1",
    seq: 1,
    mangaId: 42,
    chapterUrl: "https://reader.example/ch/1",
    imagePath: "/cache/ai_ocr_tmp/wv_snap_1.jpg",
  });

  assert.equal(updates.length, 1);
  assert.equal(updates[0].seq, 1);
  assert.equal(updates[0].statusText, "AI · 2");
  assert.equal(updates[0].errorText, null);
  assert.ok(updates[0].renderJson?.includes("Xin chào"));
});

test("WebViewTranslateBridge cancels in-flight translation on scroll and drops stale overlay", async () => {
  let resolveFirst: ((value: PageRenderJson) => void) | null = null;
  let cancelCalls = 0;
  const updates: number[] = [];

  const bridge = new WebViewTranslateBridge({
    translateSnapshot: () =>
      new Promise<PageRenderJson>((resolve) => {
        resolveFirst = resolve;
      }),
    cancelTranslate: async () => {
      cancelCalls += 1;
    },
    updateOverlay: async (_sid, seq) => {
      updates.push(seq);
    },
    formatError: (err) => String(err),
    statusNoText: () => "No text",
    statusDone: (count) => `AI · ${count}`,
    statusReady: () => "AI Translate",
  });

  const firstRun = bridge.handleCapture({
    sessionId: "wvtr-2",
    seq: 1,
    mangaId: 42,
    chapterUrl: "https://reader.example/ch/1",
    imagePath: "/cache/ai_ocr_tmp/wv_snap_1.jpg",
  });

  bridge.handleCancel({ sessionId: "wvtr-2", seq: 2 });
  assert.equal(cancelCalls, 1);

  resolveFirst?.(sampleRenderJson(3));
  await firstRun;

  assert.deepEqual(updates, []);
});

test("WebViewTranslateBridge handles empty layers, SAME_SOURCE_TARGET, and errors cleanly", async () => {
  const updates: Array<{ renderJson: string | null; statusText: string; errorText: string | null }> = [];
  let mode: "empty" | "same" | "error" = "empty";

  const bridge = new WebViewTranslateBridge({
    translateSnapshot: async () => {
      if (mode === "empty") return sampleRenderJson(0);
      if (mode === "same") throw new Error("SAME_SOURCE_TARGET: vi");
      throw new Error("INVALID_API_KEY");
    },
    cancelTranslate: async () => {},
    updateOverlay: async (_sid, _seq, renderJson, statusText, errorText) => {
      updates.push({ renderJson, statusText, errorText });
    },
    formatError: (err) => `Formatted: ${String(err)}`,
    statusNoText: () => "No text",
    statusDone: (count) => `AI · ${count}`,
    statusReady: () => "AI Translate",
  });

  await bridge.handleCapture({
    sessionId: "wvtr-3",
    seq: 1,
    mangaId: 1,
    chapterUrl: "https://reader.example/ch/1",
    imagePath: "/cache/ai_ocr_tmp/a.jpg",
  });
  mode = "same";
  await bridge.handleCapture({
    sessionId: "wvtr-3",
    seq: 2,
    mangaId: 1,
    chapterUrl: "https://reader.example/ch/1",
    imagePath: "/cache/ai_ocr_tmp/b.jpg",
  });
  mode = "error";
  await bridge.handleCapture({
    sessionId: "wvtr-3",
    seq: 3,
    mangaId: 1,
    chapterUrl: "https://reader.example/ch/1",
    imagePath: "/cache/ai_ocr_tmp/c.jpg",
  });

  assert.deepEqual(updates[0], { renderJson: null, statusText: "No text", errorText: null });
  assert.deepEqual(updates[1], { renderJson: null, statusText: "AI Translate", errorText: null });
  assert.equal(updates[2].renderJson, null);
  assert.ok(updates[2].errorText?.includes("INVALID_API_KEY"));
  assert.ok(FETCH_FAILURE_STRINGS.readerTranslateBtn.length > 0);
  assert.ok(FETCH_FAILURE_STRINGS_EN.readerTranslateBtn.length > 0);
});

test("Login warning enforces one-shot retry cap without infinite loop and separates paid content", () => {
  const ctrl = new FetchFailureQueueController();
  const baseTime = 1_750_000_000_000;
  const loginFailure: FetchFailure = {
    kind: "loginRequired",
    url: "https://member.example/manga/ch-1",
    host: "member.example",
    expired: false,
  };

  const first = ctrl.enqueue(loginFailure, loginFailure.url, undefined, { nowMs: baseTime });
  assert.equal(first?.variant, "loginWarning");

  ctrl.markLoginRetryAttempt(loginFailure.url, loginFailure.host, baseTime + 1000);
  ctrl.retryActive();
  assert.equal(ctrl.active, null);

  const afterOneRetry = ctrl.enqueue(
    { ...loginFailure, expired: true },
    loginFailure.url,
    undefined,
    { explicitRetry: true, nowMs: baseTime + 2500 }
  );
  assert.equal(afterOneRetry?.variant, "loginRetryFailed");

  ctrl.dismissActive(false);
  assert.equal(ctrl.hasLoginRetryAttempt(loginFailure.url, loginFailure.host, baseTime + 3000), false);

  const laterExpired = ctrl.enqueue(
    { ...loginFailure, expired: true },
    loginFailure.url,
    undefined,
    { explicitRetry: true, nowMs: baseTime + 4000 }
  );
  assert.equal(laterExpired?.variant, "loginWarning");

  const parsedSourceLogin = parseSourceAuthFailure(
    { code: "SESSION_EXPIRED", url: "https://source.example/catalog", host: "source.example" },
    "https://source.example/catalog"
  );
  assert.deepEqual(parsedSourceLogin, {
    kind: "loginRequired",
    url: "https://source.example/catalog",
    host: "source.example",
    expired: true,
  });

  const parsedPaid = parseSourceAuthFailure(
    { code: "PAYWALL_OR_SUBSCRIPTION_REQUIRED", url: "https://source.example/vip/1" },
    "https://source.example/vip/1"
  );
  assert.equal(parsedPaid?.kind, "paidContent");
  assert.equal(failureToDialogVariant(parsedPaid!), "paidContent");

  const parsedCamelReport = parseSourceAuthFailure(
    {
      kind: "source_failure",
      report: { errorCode: "LOGIN_REQUIRED", url: "https://source.example/catalog" },
    },
    "https://source.example/catalog"
  );
  assert.deepEqual(parsedCamelReport, {
    kind: "loginRequired",
    url: "https://source.example/catalog",
    host: "source.example",
    expired: false,
  });

  const parsedHttp401 = parseSourceAuthFailure(
    { kind: "http_error", status: 401, message: "HTTP 401" },
    "https://source.example/catalog"
  );
  assert.equal(parsedHttp401?.kind, "loginRequired");
  assert.equal(parsedHttp401?.host, "source.example");
});
