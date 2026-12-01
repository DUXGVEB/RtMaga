import { api } from "../api";
import type { FullDictionary } from "../i18n";
import type {
  ReadingNotificationDeepLink,
  ReadingNotificationLabels,
  ReadingNotificationPrivacyMode,
  ReadingProgressNotificationInput,
} from "../types";
import { deviceEnv } from "./deviceEnv.svelte";
import { settingsStore } from "./settings.svelte";

const SENSITIVE_AGE_RATINGS_EXACT: ReadonlySet<string> = new Set([
  "18",
  "18+",
  "+18",
  "r18",
  "r-18",
  "r+",
  "nc-17",
  "nc17",
  "x",
  "rx",
  "m",
  "ao",
  "adult",
  "adults",
  "adults only",
  "mature",
  "nsfw",
  "explicit",
  "erotica",
  "erotic",
  "pornographic",
  "hentai",
  "ecchi",
  "suggestive",
]);

const SENSITIVE_TAG_TOKENS: ReadonlySet<string> = new Set([
  "18+",
  "+18",
  "r18",
  "r-18",
  "nc-17",
  "nc17",
  "adult",
  "adults only",
  "mature",
  "ecchi",
  "nsfw",
  "hentai",
  "gore",
  "guro",
  "smut",
  "smuts",
  "erotica",
  "erotic",
  "pornographic",
  "explicit",
  "suggestive",
  "sexual violence",
  "sexual content",
  "borderline h",
  "nudity",
]);

const SEGMENT_SPLIT_RE = /[/|,;()[\]:]+/;
const THROTTLE_MS = 2500;
const NEXT_CHAPTER_THRESHOLD = 0.95;

function normalizeToken(raw: string): string {
  return raw.trim().toLowerCase().replace(/\s+/g, " ");
}

function matchesSensitiveTag(raw: string): boolean {
  const norm = normalizeToken(raw);
  if (!norm) return false;
  if (SENSITIVE_TAG_TOKENS.has(norm)) return true;

  for (const segment of norm.split(SEGMENT_SPLIT_RE)) {
    const seg = segment.trim();
    if (!seg) continue;
    if (SENSITIVE_TAG_TOKENS.has(seg)) return true;
    for (const word of seg.split(" ")) {
      if (SENSITIVE_TAG_TOKENS.has(word)) return true;
    }
  }
  return false;
}

/**
 * Case-insensitive classifier detecting age-restricted ratings or sensitive tags/genres
 * (`18+`, `adult`, `mature`, `ecchi`, `nsfw`, `hentai`, `gore`, `smut`/`smuts`, etc.)
 * without false positives on benign tags such as `Mystery` or `Seinen`.
 */
export function isSensitiveMangaMetadata(
  ageRating: string | null | undefined,
  tags: readonly string[] | null | undefined = [],
  genres: readonly string[] | null | undefined = []
): boolean {
  if (ageRating) {
    const norm = normalizeToken(ageRating);
    if (norm && (SENSITIVE_AGE_RATINGS_EXACT.has(norm) || matchesSensitiveTag(norm))) {
      return true;
    }
  }
  if (tags?.some((tag) => matchesSensitiveTag(tag))) return true;
  if (genres?.some((genre) => matchesSensitiveTag(genre))) return true;
  return false;
}

/**
 * Evaluates whether Privacy Mode is active for the given setting and manga metadata.
 */
export function isReadingPrivacyActive(
  mode: ReadingNotificationPrivacyMode,
  ageRating: string | null | undefined,
  tags: readonly string[] | null | undefined = [],
  genres: readonly string[] | null | undefined = []
): boolean {
  if (mode === "always") return true;
  if (mode === "off") return false;
  return isSensitiveMangaMetadata(ageRating, tags, genres);
}

/**
 * Extracts localized Android notification strings from the active in-app i18n dictionary.
 */
export function buildReadingNotificationLabels(t: FullDictionary): ReadingNotificationLabels {
  return {
    channelName: t.readingNotifSection,
    channelDescription: t.readingNotifEnableDesc,
    chapterPrefix: t.readingNotifChapterShort,
    pageLabel: t.readingNotifPageLabel,
    continueAction: t.continueReading,
    nextChapterAction: t.nextChapter,
    openPopupAction: t.readingNotifOpenPopupAction,
    privacyPlaceholderTitle: t.readingNotifPrivacyTitle,
    privacyPlaceholderSubtitle: t.readingNotifPrivacySubtitle,
  };
}

export type ReadingProgressNotificationSnapshot = Omit<ReadingProgressNotificationInput, "labels">;

declare global {
  interface Window {
    __rtmagaPendingReadingAction?: ReadingNotificationDeepLink | null;
  }
}

class ReadingNotificationStore {
  private lastSentAt = 0;
  private lastChapterUrl = "";
  private lastAboveNextThreshold = false;
  private lastSentActive = false;
  private hasPosted = false;
  private throttleTimer: number | null = null;
  private pendingSnapshot: ReadingProgressNotificationSnapshot | null = null;
  private handledNonces = new Set<string>();
  private actionHandler: ((action: ReadingNotificationDeepLink) => void) | null = null;

  private isValidDeepLink(raw: unknown): raw is ReadingNotificationDeepLink {
    if (!raw || typeof raw !== "object") return false;
    const obj = raw as Record<string, unknown>;
    return (
      typeof obj.mangaId === "number" &&
      obj.mangaId > 0 &&
      typeof obj.chapterUrl === "string" &&
      obj.chapterUrl.trim().length > 0
    );
  }

  private deliverAction(raw: unknown) {
    if (!this.isValidDeepLink(raw) || !this.actionHandler) return;
    const nonce =
      typeof raw.nonce === "string" && raw.nonce.trim().length > 0
        ? raw.nonce
        : `${raw.mangaId}:${raw.chapterUrl}:${raw.pageIndex}:${raw.actionKind}`;
    if (this.handledNonces.has(nonce)) return;
    this.handledNonces.add(nonce);
    if (this.handledNonces.size > 32) {
      const oldest = this.handledNonces.values().next().value;
      if (oldest) this.handledNonces.delete(oldest);
    }

    const normalized: ReadingNotificationDeepLink = {
      nonce,
      mangaId: raw.mangaId,
      chapterUrl: raw.chapterUrl.trim(),
      pageIndex: Math.max(0, Math.floor(Number(raw.pageIndex) || 0)),
      scrollRatio: Math.min(1, Math.max(0, Number(raw.scrollRatio) || 0)),
      actionKind: raw.actionKind === "next_chapter" ? "next_chapter" : "continue",
      openedInPopup: Boolean(raw.openedInPopup),
    };
    this.actionHandler(normalized);
  }

  private async pollPendingAction() {
    if (!deviceEnv.isAndroid) return;
    try {
      const pending = await api.takePendingReadingNotificationAction();
      if (pending) {
        this.deliverAction(pending);
      }
    } catch {
      // Ignore outside Tauri Android runtime.
    }
  }

  /**
   * Subscribes to Android reading-notification deep-link actions (both warm `onNewIntent` events
   * and cold-start buffered actions). Returns a cleanup callback for `App.svelte` teardown.
   */
  init(onAction: (action: ReadingNotificationDeepLink) => void): () => void {
    this.actionHandler = onAction;
    if (typeof window === "undefined") {
      return () => {
        this.actionHandler = null;
      };
    }

    const onCustomEvent = (ev: Event) => {
      const detail = (ev as CustomEvent<ReadingNotificationDeepLink>).detail;
      if (detail) {
        window.__rtmagaPendingReadingAction = null;
        this.deliverAction(detail);
        // Drain native queue as well so a subsequent visibility check never re-emits it.
        void api.takePendingReadingNotificationAction().catch(() => {});
      }
    };

    const onVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        void this.pollPendingAction();
      }
    };

    window.addEventListener("rtmaga:reading-notification-action", onCustomEvent);
    document.addEventListener("visibilitychange", onVisibilityChange);

    if (window.__rtmagaPendingReadingAction) {
      const buffered = window.__rtmagaPendingReadingAction;
      window.__rtmagaPendingReadingAction = null;
      this.deliverAction(buffered);
    }
    void this.pollPendingAction();

    return () => {
      window.removeEventListener("rtmaga:reading-notification-action", onCustomEvent);
      document.removeEventListener("visibilitychange", onVisibilityChange);
      this.actionHandler = null;
    };
  }

  private dispatchNow(snapshot: ReadingProgressNotificationSnapshot) {
    this.pendingSnapshot = null;
    if (this.throttleTimer !== null && typeof window !== "undefined") {
      window.clearTimeout(this.throttleTimer);
      this.throttleTimer = null;
    }

    const prefs = settingsStore.value.readingNotification;
    if (!prefs?.enabled) {
      if (this.hasPosted) {
        this.dismiss();
      }
      return;
    }

    this.lastSentAt = Date.now();
    this.lastChapterUrl = snapshot.chapterUrl;
    this.lastAboveNextThreshold =
      snapshot.progressRatio > NEXT_CHAPTER_THRESHOLD && Boolean(snapshot.nextChapterUrl?.trim());
    this.lastSentActive = snapshot.isActiveReading;
    this.hasPosted = true;

    const payload: ReadingProgressNotificationInput = {
      ...snapshot,
      labels: buildReadingNotificationLabels(settingsStore.t),
    };
    void api.updateReadingProgressNotification(payload).catch(() => {
      // Never interrupt reading flow if notification bridge is unavailable.
    });
  }

  /**
   * Emits a reading progress or post-exit update to the Android notification service.
   * Throttles high-frequency scroll updates while flushing immediately on chapter change,
   * crossing the >95% `Next Chapter` threshold, or exiting/backgrounding the reader.
   */
  syncProgress(snapshot: ReadingProgressNotificationSnapshot, immediate = false) {
    if (!deviceEnv.isAndroid) return;
    if (!snapshot.mangaId || !snapshot.chapterUrl.trim()) return;

    const prefs = settingsStore.value.readingNotification;
    if (!prefs?.enabled) {
      if (this.hasPosted) {
        this.dismiss();
      }
      return;
    }

    const now = Date.now();
    const aboveThreshold =
      snapshot.progressRatio > NEXT_CHAPTER_THRESHOLD && Boolean(snapshot.nextChapterUrl?.trim());
    const chapterChanged = snapshot.chapterUrl !== this.lastChapterUrl;
    const thresholdFlipped = aboveThreshold !== this.lastAboveNextThreshold;
    const activeStateChanged = snapshot.isActiveReading !== this.lastSentActive;

    if (
      immediate ||
      !snapshot.isActiveReading ||
      chapterChanged ||
      thresholdFlipped ||
      activeStateChanged ||
      now - this.lastSentAt >= THROTTLE_MS
    ) {
      this.dispatchNow(snapshot);
      return;
    }

    this.pendingSnapshot = snapshot;
    if (this.throttleTimer === null && typeof window !== "undefined") {
      const waitMs = Math.max(120, THROTTLE_MS - (now - this.lastSentAt));
      this.throttleTimer = window.setTimeout(() => {
        this.throttleTimer = null;
        if (this.pendingSnapshot) {
          this.dispatchNow(this.pendingSnapshot);
        }
      }, waitMs);
    }
  }

  /**
   * Dismisses any active Android reading progress notification and cancels pending updates.
   */
  dismiss() {
    this.pendingSnapshot = null;
    if (this.throttleTimer !== null && typeof window !== "undefined") {
      window.clearTimeout(this.throttleTimer);
      this.throttleTimer = null;
    }
    this.hasPosted = false;
    if (!deviceEnv.isAndroid) return;
    void api.dismissReadingProgressNotification().catch(() => {
      // Ignore outside Tauri Android runtime.
    });
  }
}

export const readingNotificationStore = new ReadingNotificationStore();
