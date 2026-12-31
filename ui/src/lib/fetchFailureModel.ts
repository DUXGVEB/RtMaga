import { getFetchFailureStrings } from "./fetchFailureStrings.ts";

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
      kind: "loginRequired";
      url: string;
      host: string;
      expired?: boolean;
    }
  | {
      kind: "paidContent";
      url: string;
      host: string;
    }
  | {
      kind: "canvasProtected";
      url: string;
      host: string;
      signals?: string[];
      canvas_count?: number;
      html_image_count?: number;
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
  | "loginWarning"
  | "loginNotDetected"
  | "loginRetryFailed"
  | "loginGoogleBlocked"
  | "loginTimedOut"
  | "paidContent"
  | "challenge"
  | "challengeConfirm"
  | "challengeUnbypassable"
  | "challengeTimedOut"
  | "canvasProtected"
  | "offline"
  | "timeout"
  | "webviewUnavailable"
  | "other";

export interface ChallengeConfirmMeta {
  finalUrl: string;
  userAgent: string;
  expiresInSecs: number;
}

export interface FailureDialogEntry {
  id: number;
  variant: FailureDialogVariant;
  failure: FetchFailure;
  url: string;
  host: string;
  mangaId?: number;
  onRetry?: () => void;
  challengeMeta?: ChallengeConfirmMeta;
}

export function fetchFailurePriority(failure: FetchFailure): number {
  switch (failure.kind) {
    case "networkBlocked":
      return 0;
    case "loginRequired":
      return 1;
    case "paidContent":
      return 2;
    case "challenge":
      return 3;
    case "canvasProtected":
      return 4;
    case "metadataMissing":
      return 5;
    case "other":
      return 6;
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
      parsed.kind === "loginRequired" ||
      parsed.kind === "paidContent" ||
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

export function parseSourceAuthFailure(err: unknown, fallbackUrl: string): FetchFailure | null {
  if (!err || typeof err !== "object") {
    const raw = extractRawErrorMessage(err);
    if (raw.startsWith("LOGIN_REQUIRED:")) {
      const targetUrl = raw.slice("LOGIN_REQUIRED:".length).trim() || fallbackUrl;
      return {
        kind: "loginRequired",
        url: targetUrl,
        host: extractHostKey(targetUrl),
        expired: false,
      };
    }
    if (raw.startsWith("PAID_CONTENT:")) {
      const targetUrl = raw.slice("PAID_CONTENT:".length).trim() || fallbackUrl;
      return {
        kind: "paidContent",
        url: targetUrl,
        host: extractHostKey(targetUrl),
      };
    }
    return null;
  }

  const obj = err as {
    kind?: string;
    code?: string;
    status?: number;
    host?: string;
    url?: string;
    report?: { code?: string; errorCode?: string; url?: string; host?: string | null };
  };
  const code = obj.code ?? obj.report?.errorCode ?? obj.report?.code;
  const targetUrl = obj.url || obj.report?.url || fallbackUrl;
  const host = extractHostKey(targetUrl, obj.host ?? obj.report?.host ?? undefined);

  if (code === "LOGIN_REQUIRED" || code === "SESSION_EXPIRED") {
    return {
      kind: "loginRequired",
      url: targetUrl,
      host,
      expired: code === "SESSION_EXPIRED",
    };
  }
  if (code === "PAYWALL_OR_SUBSCRIPTION_REQUIRED") {
    return {
      kind: "paidContent",
      url: targetUrl,
      host,
    };
  }
  if ((obj.kind === "access_restricted" || obj.kind === "http_error") && obj.status === 401) {
    return {
      kind: "loginRequired",
      url: targetUrl,
      host,
      expired: false,
    };
  }
  if ((obj.kind === "access_restricted" || obj.kind === "http_error") && obj.status === 402) {
    return {
      kind: "paidContent",
      url: targetUrl,
      host,
    };
  }
  return null;
}

export function normalizeUrlKey(url: string): string {
  return url.trim().replace(/\/+$/, "");
}

export function extractHostKey(url: string, fallbackHost?: string): string {
  const raw = fallbackHost && fallbackHost.trim() ? fallbackHost.trim().toLowerCase() : "";
  if (raw) {
    const clean = raw.replace(/\.+$/, "");
    return clean.startsWith("www.") ? clean.slice(4) : clean;
  }
  try {
    const clean = new URL(url).hostname.toLowerCase().replace(/\.+$/, "");
    return clean.startsWith("www.") ? clean.slice(4) : clean;
  } catch {
    return "";
  }
}

function isChallengeFamilyVariant(variant: FailureDialogVariant): boolean {
  return (
    variant === "challenge" ||
    variant === "challengeConfirm" ||
    variant === "challengeUnbypassable" ||
    variant === "challengeTimedOut"
  );
}

function isLoginFamilyVariant(variant: FailureDialogVariant): boolean {
  return (
    variant === "loginWarning" ||
    variant === "loginNotDetected" ||
    variant === "loginRetryFailed" ||
    variant === "loginGoogleBlocked" ||
    variant === "loginTimedOut"
  );
}

export function resolveNetworkBlockedCopy(
  failure: Extract<FetchFailure, { kind: "networkBlocked" }>,
  lang = "vi"
): { title: string; body: string; needsVpn: boolean } {
  const s = getFetchFailureStrings(lang);
  if (failure.already_recommended_dns || failure.reason === "sniOrIpBlocked") {
    return {
      title: s.networkBlockedTitle,
      body: s.networkBlockedVpnNeeded,
      needsVpn: true,
    };
  }
  const otherDns = failure.other_private_dns?.trim();
  if (otherDns) {
    return {
      title: s.networkBlockedTitle,
      body: s.networkBlockedSwitchDns(otherDns),
      needsVpn: false,
    };
  }
  return {
    title: s.networkBlockedTitle,
    body: s.networkBlockedDnsGuide,
    needsVpn: false,
  };
}

export function failureToDialogVariant(failure: FetchFailure): FailureDialogVariant | null {
  switch (failure.kind) {
    case "networkBlocked":
      return "networkBlocked";
    case "loginRequired":
      return "loginWarning";
    case "paidContent":
      return "paidContent";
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

const CHALLENGE_ATTEMPT_TTL_MS = 120_000;
const LOGIN_RETRY_ATTEMPT_TTL_MS = 90_000;

export class FetchFailureQueueController {
  private nextId = 1;
  private activeEntry: FailureDialogEntry | null = null;
  private queue: FailureDialogEntry[] = [];
  private shownNetworkBlockedHosts = new Set<string>();
  private cancelledUrls = new Set<string>();
  private confirmedChallengeAttempts = new Map<string, number>();
  private loginRetryAttempts = new Map<string, number>();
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

  markChallengeConfirmedAttempt(url: string, host?: string, nowMs = Date.now()): void {
    const urlKey = normalizeUrlKey(url);
    const hostKey = extractHostKey(url, host);
    if (urlKey) this.confirmedChallengeAttempts.set(`url:${urlKey}`, nowMs);
    if (hostKey) this.confirmedChallengeAttempts.set(`host:${hostKey}`, nowMs);
  }

  hasConfirmedChallengeAttempt(url: string, host?: string, nowMs = Date.now()): boolean {
    const urlKey = normalizeUrlKey(url);
    const hostKey = extractHostKey(url, host);
    const keys = [
      ...(urlKey ? [`url:${urlKey}`] : []),
      ...(hostKey ? [`host:${hostKey}`] : []),
    ];
    for (const key of keys) {
      const ts = this.confirmedChallengeAttempts.get(key);
      if (ts === undefined) continue;
      if (nowMs - ts <= CHALLENGE_ATTEMPT_TTL_MS) {
        return true;
      }
      this.confirmedChallengeAttempts.delete(key);
    }
    return false;
  }

  clearChallengeAttempt(url: string, host?: string): void {
    const urlKey = normalizeUrlKey(url);
    const hostKey = extractHostKey(url, host);
    if (urlKey) this.confirmedChallengeAttempts.delete(`url:${urlKey}`);
    if (hostKey) {
      this.confirmedChallengeAttempts.delete(`host:${hostKey}`);
      for (const key of Array.from(this.confirmedChallengeAttempts.keys())) {
        if (key.startsWith("url:") && extractHostKey(key.slice(4)) === hostKey) {
          this.confirmedChallengeAttempts.delete(key);
        }
      }
    }
  }

  markLoginRetryAttempt(url: string, host?: string, nowMs = Date.now()): void {
    const urlKey = normalizeUrlKey(url);
    const hostKey = extractHostKey(url, host);
    if (urlKey) this.loginRetryAttempts.set(`url:${urlKey}`, nowMs);
    if (hostKey) this.loginRetryAttempts.set(`host:${hostKey}`, nowMs);
  }

  hasLoginRetryAttempt(url: string, host?: string, nowMs = Date.now()): boolean {
    const urlKey = normalizeUrlKey(url);
    const hostKey = extractHostKey(url, host);
    const keys = [
      ...(urlKey ? [`url:${urlKey}`] : []),
      ...(hostKey ? [`host:${hostKey}`] : []),
    ];
    for (const key of keys) {
      const ts = this.loginRetryAttempts.get(key);
      if (ts === undefined) continue;
      if (nowMs - ts <= LOGIN_RETRY_ATTEMPT_TTL_MS) {
        return true;
      }
      this.loginRetryAttempts.delete(key);
    }
    return false;
  }

  clearLoginRetryAttempt(url: string, host?: string): void {
    const urlKey = normalizeUrlKey(url);
    const hostKey = extractHostKey(url, host);
    if (urlKey) this.loginRetryAttempts.delete(`url:${urlKey}`);
    if (hostKey) {
      this.loginRetryAttempts.delete(`host:${hostKey}`);
      for (const key of Array.from(this.loginRetryAttempts.keys())) {
        if (key.startsWith("url:") && extractHostKey(key.slice(4)) === hostKey) {
          this.loginRetryAttempts.delete(key);
        }
      }
    }
  }

  resetHostNetworkPrompt(host: string): void {
    const clean = extractHostKey("", host);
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
    opts?: { mangaId?: number; explicitRetry?: boolean; nowMs?: number }
  ): FailureDialogEntry | null {
    let variant = failureToDialogVariant(failure);
    if (!variant) return null;
    const url = failure.url || fallbackUrl;
    const host = extractHostKey(url, failure.host);
    const urlKey = normalizeUrlKey(url);
    const nowMs = opts?.nowMs ?? Date.now();

    if (opts?.explicitRetry) {
      this.cancelledUrls.delete(urlKey);
      if (variant === "networkBlocked" && host) {
        this.shownNetworkBlockedHosts.delete(host);
      }
    }

    if (this.cancelledUrls.has(urlKey)) {
      return null;
    }

    if (variant === "challenge" && this.hasConfirmedChallengeAttempt(url, host, nowMs)) {
      variant = "challengeUnbypassable";
    }

    if (variant === "loginWarning" && this.hasLoginRetryAttempt(url, host, nowMs)) {
      variant = "loginRetryFailed";
    }

    if (variant === "networkBlocked" && host) {
      if (this.shownNetworkBlockedHosts.has(host)) {
        return null;
      }
      this.shownNetworkBlockedHosts.add(host);
    }

    const sameSlot = (item: FailureDialogEntry): boolean => {
      if (item.host !== host) return false;
      if (item.variant === variant) return true;
      if (isChallengeFamilyVariant(item.variant) && isChallengeFamilyVariant(variant)) return true;
      return isLoginFamilyVariant(item.variant) && isLoginFamilyVariant(variant);
    };

    if (this.activeEntry && sameSlot(this.activeEntry)) {
      return this.activeEntry;
    }
    const queuedDup = this.queue.find(sameSlot);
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

  replaceActiveVariant(variant: FailureDialogVariant, challengeMeta?: ChallengeConfirmMeta): void {
    if (!this.activeEntry) return;
    this.activeEntry = {
      ...this.activeEntry,
      variant,
      challengeMeta: challengeMeta !== undefined ? challengeMeta : this.activeEntry.challengeMeta,
    };
  }

  dismissActive(markCancelled: boolean): FailureDialogEntry | null {
    const prev = this.activeEntry;
    if (prev) {
      if (markCancelled) {
        this.markUrlCancelled(prev.url);
      }
      if (prev.variant === "challengeUnbypassable") {
        this.clearChallengeAttempt(prev.url, prev.host);
      }
      if (
        prev.variant === "loginRetryFailed" ||
        prev.variant === "loginNotDetected" ||
        prev.variant === "loginGoogleBlocked"
      ) {
        this.clearLoginRetryAttempt(prev.url, prev.host);
      }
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
