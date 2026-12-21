import { FETCH_FAILURE_STRINGS } from "./fetchFailureStrings.ts";

export const FETCH_FAILURE_PREFIX = "FETCH_FAILURE_JSON:";

export type NetworkBlockReason = "dnsBlocked" | "sniOrIpBlocked";

export type FetchFailure =
  | {
      kind: "networkBlocked";
      url: string;
      host: string;
      reason: NetworkBlockReason;
      private_dns_mode?: string | null;
      private_dns_specifier?: string | null;
      already_recommended_dns?: boolean;
      other_private_dns?: string | null;
    }
  | {
      kind: "challenge";
      url: string;
      host: string;
      status?: number | null;
      markers?: string[];
    }
  | {
      kind: "canvasProtected";
      url: string;
      host: string;
      signals?: string[];
    }
  | {
      kind: "metadataMissing";
      url: string;
      host: string;
      title: string;
    }
  | {
      kind: "other";
      url: string;
      host: string;
      detail: string;
      is_offline: boolean;
      is_timeout: boolean;
      webview_unavailable: boolean;
    };

export type FailureDialogVariant =
  | "networkBlocked"
  | "challenge"
  | "challengeTimedOut"
  | "canvasProtected"
  | "offline"
  | "timeout"
  | "webviewUnavailable"
  | "other";

export interface FailureDialogEntry {
  id: number;
  variant: FailureDialogVariant;
  failure: FetchFailure;
  url: string;
  host: string;
  mangaId?: number;
  onRetry?: () => void;
}

export function fetchFailurePriority(failure: FetchFailure): number {
  switch (failure.kind) {
    case "networkBlocked":
      return 0;
    case "challenge":
      return 1;
    case "canvasProtected":
      return 2;
    case "metadataMissing":
      return 3;
    case "other":
      return 4;
  }
}

export function selectHighestFetchFailure(failures: FetchFailure[]): FetchFailure | null {
  if (failures.length === 0) return null;
  let best = failures[0];
  let bestPrio = fetchFailurePriority(best);
  for (let i = 1; i < failures.length; i += 1) {
    const cand = failures[i];
    const prio = fetchFailurePriority(cand);
    if (prio < bestPrio) {
      best = cand;
      bestPrio = prio;
    }
  }
  return best;
}

export function extractRawErrorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object") {
    const obj = err as { message?: unknown; detail?: unknown };
    if (typeof obj.message === "string") return obj.message;
    if (typeof obj.detail === "string") return obj.detail;
  }
  if (err instanceof Error) return err.message;
  return "";
}

export function parseFetchFailure(err: unknown): FetchFailure | null {
  const raw = extractRawErrorMessage(err).trim();
  if (!raw) return null;
  const idx = raw.indexOf(FETCH_FAILURE_PREFIX);
  if (idx < 0) return null;
  const payload = raw.slice(idx + FETCH_FAILURE_PREFIX.length).trim();
  try {
    const parsed = JSON.parse(payload) as Partial<FetchFailure>;
    if (!parsed || typeof parsed.kind !== "string") return null;
    if (
      parsed.kind === "networkBlocked" ||
      parsed.kind === "challenge" ||
      parsed.kind === "canvasProtected" ||
      parsed.kind === "metadataMissing" ||
      parsed.kind === "other"
    ) {
      return parsed as FetchFailure;
    }
    return null;
  } catch {
    return null;
  }
}

export function normalizeUrlKey(url: string): string {
  return url.trim().replace(/\/+$/, "");
}

export function extractHostKey(url: string, fallbackHost?: string): string {
  if (fallbackHost && fallbackHost.trim()) return fallbackHost.trim().toLowerCase();
  try {
    return new URL(url).hostname.toLowerCase();
  } catch {
    return "";
  }
}

export function resolveNetworkBlockedCopy(
  failure: Extract<FetchFailure, { kind: "networkBlocked" }>
): { title: string; body: string; needsVpn: boolean } {
  if (failure.already_recommended_dns || failure.reason === "sniOrIpBlocked") {
    return {
      title: FETCH_FAILURE_STRINGS.networkBlockedTitle,
      body: FETCH_FAILURE_STRINGS.networkBlockedVpnNeeded,
      needsVpn: true,
    };
  }
  const otherDns = failure.other_private_dns?.trim();
  if (otherDns) {
    return {
      title: FETCH_FAILURE_STRINGS.networkBlockedTitle,
      body: FETCH_FAILURE_STRINGS.networkBlockedSwitchDns(otherDns),
      needsVpn: false,
    };
  }
  return {
    title: FETCH_FAILURE_STRINGS.networkBlockedTitle,
    body: FETCH_FAILURE_STRINGS.networkBlockedDnsGuide,
    needsVpn: false,
  };
}

export function failureToDialogVariant(failure: FetchFailure): FailureDialogVariant | null {
  switch (failure.kind) {
    case "networkBlocked":
      return "networkBlocked";
    case "challenge":
      return "challenge";
    case "canvasProtected":
      return "canvasProtected";
    case "metadataMissing":
      return null;
    case "other":
      if (failure.is_offline) return "offline";
      if (failure.is_timeout) return "timeout";
      if (failure.webview_unavailable) return "webviewUnavailable";
      return "other";
  }
}

export class FetchFailureQueueController {
  private nextId = 1;
  private activeEntry: FailureDialogEntry | null = null;
  private queue: FailureDialogEntry[] = [];
  private shownNetworkBlockedHosts = new Set<string>();
  private cancelledUrls = new Set<string>();
  private pendingForegroundRetry: (() => void) | null = null;

  get active(): FailureDialogEntry | null {
    return this.activeEntry;
  }

  get pendingCount(): number {
    return this.queue.length;
  }

  isUrlCancelled(url: string): boolean {
    return this.cancelledUrls.has(normalizeUrlKey(url));
  }

  clearUrlCancelled(url: string): void {
    this.cancelledUrls.delete(normalizeUrlKey(url));
  }

  markUrlCancelled(url: string): void {
    const key = normalizeUrlKey(url);
    if (key) this.cancelledUrls.add(key);
  }

  resetHostNetworkPrompt(host: string): void {
    const clean = host.trim().toLowerCase();
    if (clean) this.shownNetworkBlockedHosts.delete(clean);
  }

  armForegroundRetry(retry: (() => void) | undefined): void {
    this.pendingForegroundRetry = retry ?? null;
  }

  consumeForegroundRetry(): (() => void) | null {
    const fn = this.pendingForegroundRetry;
    this.pendingForegroundRetry = null;
    return fn;
  }

  enqueue(
    failure: FetchFailure,
    fallbackUrl: string,
    onRetry?: () => void,
    opts?: { mangaId?: number; explicitRetry?: boolean }
  ): FailureDialogEntry | null {
    const variant = failureToDialogVariant(failure);
    if (!variant) return null;
    const url = failure.url || fallbackUrl;
    const host = extractHostKey(url, failure.host);
    const urlKey = normalizeUrlKey(url);

    if (opts?.explicitRetry) {
      this.cancelledUrls.delete(urlKey);
      if (variant === "networkBlocked" && host) {
        this.shownNetworkBlockedHosts.delete(host);
      }
    }

    if (this.cancelledUrls.has(urlKey)) {
      return null;
    }

    if (variant === "networkBlocked" && host) {
      if (this.shownNetworkBlockedHosts.has(host)) {
        return null;
      }
      this.shownNetworkBlockedHosts.add(host);
    }

    if (
      this.activeEntry &&
      this.activeEntry.variant === variant &&
      this.activeEntry.host === host
    ) {
      return this.activeEntry;
    }
    const queuedDup = this.queue.find((item) => item.variant === variant && item.host === host);
    if (queuedDup) {
      return queuedDup;
    }

    const entry: FailureDialogEntry = {
      id: this.nextId++,
      variant,
      failure,
      url,
      host,
      mangaId: opts?.mangaId,
      onRetry,
    };

    if (!this.activeEntry) {
      this.activeEntry = entry;
    } else {
      this.queue.push(entry);
    }
    return entry;
  }

  replaceActiveVariant(variant: FailureDialogVariant): void {
    if (!this.activeEntry) return;
    this.activeEntry = { ...this.activeEntry, variant };
  }

  dismissActive(markCancelled: boolean): FailureDialogEntry | null {
    const prev = this.activeEntry;
    if (prev && markCancelled) {
      this.markUrlCancelled(prev.url);
    }
    this.activeEntry = this.queue.shift() ?? null;
    return prev;
  }

  retryActive(): FailureDialogEntry | null {
    const prev = this.activeEntry;
    if (prev) {
      this.clearUrlCancelled(prev.url);
      if (prev.variant === "networkBlocked" && prev.host) {
        this.resetHostNetworkPrompt(prev.host);
      }
    }
    this.activeEntry = this.queue.shift() ?? null;
    return prev;
  }
}
