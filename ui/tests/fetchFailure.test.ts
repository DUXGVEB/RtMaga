import test from "node:test";
import assert from "node:assert/strict";
import {
  FETCH_FAILURE_PREFIX,
  FetchFailureQueueController,
  failureToDialogVariant,
  parseFetchFailure,
  resolveNetworkBlockedCopy,
  selectHighestFetchFailure,
  type FetchFailure,
} from "../src/lib/fetchFailureModel.ts";
import { FETCH_FAILURE_STRINGS } from "../src/lib/fetchFailureStrings.ts";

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
