import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getDict } from "./i18n";
import type {
  AiDownloadProgressEvent,
  AiStatusView,
  AppError,
  AppReleaseInfo,
  BackupBlockSelection,
  BackupExportResult,
  BackupImportMode,
  BackupImportReport,
  BackupPreviewView,
  BackupProgressEvent,
  BookmarkItemView,
  BookmarkSort,
  BrowserAuthOutcome,
  CacheInfo,
  CacheMangaStats,
  CacheSourceStats,
  CatalogFilterQuery,
  CatalogPageView,
  ChapterLoadEvent,
  ChapterLoadPriority,
  ChapterView,
  CrashRecoverySession,
  DeviceEnvInfo,
  DiagnosticLogEntry,
  DohConfig,
  DohTestResult,
  ExtensionCatalogPage,
  ExtensionChapterEntry,
  ExtensionError,
  ExtensionMangaDetails,
  ExtensionPageItem,
  ExtensionRepoView,
  FeedbackReportRequest,
  FlexCardClipboardResult,
  FlexCardMediaSaveResult,
  FlexCardShareResult,
  FormattedAppError,
  FormattedFeedbackReport,
  FoundUpdate,
  GlossaryEntryView,
  HiddenMangaView,
  HideAction,
  HistoryItemView,
  InstalledExtensionView,
  InstallUpdateOutcome,
  Language,
  LastReadingDestination,
  LayoutDetectionResult,
  LocalMangaLookup,
  MangaView,
  MultiSourceSearchResponse,
  NetworkProviderInfo,
  NewDiagnosticLog,
  NotificationItemView,
  NotificationPermissionInfo,
  OrientationLockMode,
  OrientationLockReply,
  PageAiResultView,
  ProxyEndpoint,
  ReadingLayoutMode,
  SeriesContextView,
  TranslationEngine,
  ProxyTestResult,
  ReaderModeOverride,
  ReaderSettings,
  ReadingNotificationDeepLink,
  ReadingNotificationShowResult,
  ReadingProgressNotificationInput,
  ResolveResponse,
  SavedDiagnosticFile,
  SavedImageOutcome,
  SavedSourceView,
  SetCoverOutcome,
  Settings,
  SettingsSection,
  SiteFilterSchema,
  SourcePlacement,
  SourceSearchStreamEvent,
  SyncDecision,
  SyncSenderMode,
  SyncStatusView,
  TachibkBackupPreview,
  TachibkImportReport,
  TachibkImportRequest,
  TranslationModelTier,
  UpdateDownloadProgress,
  UpdateProgress,
  UpdateSummary,
  VisibilityFilter,
  VisibilityPatch,
} from "./types";

export interface ImgProxyOptions {
  /** Request the original full-resolution cover image (bypassing compressed thumbnail cache). */
  full?: boolean;
  /** Hint request scheduler priority (`prefetch` yields to active foreground traffic). */
  priority?: "high" | "prefetch";
  /** Cache-busting attempt counter for retries. */
  bust?: number;
}

/**
 * Determines whether the current WebView maps Tauri custom schemes (`img://`) to
 * `http://img.localhost/` (Windows WebView2 and Android WebView), even when the
 * Android WebView is configured with a spoofed Desktop User-Agent.
 */
export function usesHttpLocalhostScheme(env?: {
  platformDataset?: string | null;
  locationHostname?: string | null;
  locationProtocol?: string | null;
  userAgent?: string | null;
}): boolean {
  const platform =
    env?.platformDataset !== undefined
      ? env.platformDataset
      : typeof document !== "undefined"
        ? document.documentElement?.dataset?.platform ?? null
        : null;
  if (platform === "windows" || platform === "android") return true;

  const hostname =
    env?.locationHostname !== undefined
      ? env.locationHostname
      : typeof window !== "undefined"
        ? window.location?.hostname ?? null
        : null;
  const protocol =
    env?.locationProtocol !== undefined
      ? env.locationProtocol
      : typeof window !== "undefined"
        ? window.location?.protocol ?? null
        : null;
  if (
    hostname &&
    (hostname === "tauri.localhost" || hostname.endsWith(".localhost")) &&
    (protocol === "http:" || protocol === "https:")
  ) {
    return true;
  }

  const ua =
    env?.userAgent !== undefined
      ? env.userAgent ?? ""
      : typeof navigator !== "undefined"
        ? navigator.userAgent ?? ""
        : "";
  return /windows|android/i.test(ua);
}

/**
 * Converts a backend-signed image token into the Tauri custom protocol URL.
 * On Windows WebView2 and Android WebView, custom schemes map to `http://<scheme>.localhost/`.
 */
export function imgProxyUrl(
  token: string,
  retry = false,
  opts?: ImgProxyOptions
): string {
  const usesHttpLocalhost = usesHttpLocalhostScheme();
  const base = usesHttpLocalhost ? `http://img.localhost/${token}` : `img://localhost/${token}`;
  const params: string[] = [];
  if (retry) params.push("retry=1");
  if (opts?.full) params.push("full=1");
  if (opts?.priority === "prefetch") params.push("p=prefetch");
  if (opts?.bust !== undefined && opts.bust > 0) params.push(`t=${opts.bust}`);
  return params.length > 0 ? `${base}?${params.join("&")}` : base;
}

export function formatAppError(
  err: unknown,
  lang: Language = "en"
): FormattedAppError {
  const t = getDict(lang);
  const isVi = lang === "vi";
  if (typeof err === "object" && err !== null && "kind" in err) {
    const e = err as AppError;
    const normalizedKind = typeof e.kind === "string" ? e.kind.trim().toLowerCase() : "";
    if (normalizedKind === "cancelled") {
      return {
        title: t.cancel,
        detail: isVi
          ? "Yêu cầu đã được hủy do chuyển trang."
          : "Request was cancelled.",
        code: "REQUEST_CANCELLED",
        failureGroup: "network",
        retryable: false,
      };
    }
    switch (e.kind) {
      case "source_failure": {
        const rep = e.report;
        const targetUrl = rep.finalUrl || rep.originalUrl;
        const title =
          (isVi ? rep.titleVi : rep.titleEn) ?? rep.titleEn ?? rep.titleVi ?? t.errGenericTitle;
        const detail =
          (isVi ? rep.explanationVi : rep.explanationEn) ??
          rep.explanationEn ??
          rep.explanationVi ??
          e.message;
        const suggestedAction =
          (isVi ? rep.suggestedActionVi : rep.suggestedActionEn) ?? undefined;
        const blockedUrl =
          e.code === "VERIFICATION_REQUIRED" ||
          rep.recoveryActions.includes("complete_verification")
            ? targetUrl
            : undefined;
        const loginUrl =
          e.code === "LOGIN_REQUIRED" ||
          e.code === "SESSION_EXPIRED" ||
          rep.recoveryActions.includes("sign_in_via_browser")
            ? targetUrl
            : undefined;
        const externalUrl =
          rep.browserReadingAvailable || e.code === "PAYWALL_OR_SUBSCRIPTION_REQUIRED"
            ? targetUrl
            : undefined;
        return {
          title,
          detail,
          blockedUrl,
          loginUrl,
          externalUrl,
          code: e.code,
          failureGroup: rep.failureGroup ?? undefined,
          suggestedAction,
          retryable: rep.retryable,
          userInteractionRequired: rep.userInteractionRequired,
          browserReadingAvailable:
            rep.browserReadingAvailable || e.code === "PAYWALL_OR_SUBSCRIPTION_REQUIRED",
          report: rep,
        };
      }
      case "invalid_url":
        return {
          title: t.errInvalidUrlTitle,
          detail: `${t.errInvalidUrlDetail} (${e.message})`,
          code: "INVALID_URL",
          failureGroup: "source_detection",
        };
      case "unsupported_source":
        return {
          title: t.errUnsupportedSourceTitle(e.host),
          detail: e.message,
          code: "UNSUPPORTED_WEBSITE",
          failureGroup: "source_detection",
        };
      case "timeout":
        return {
          title: t.errTimeoutTitle,
          detail: e.message,
          code: "NETWORK_TIMEOUT",
          failureGroup: "network",
          retryable: true,
        };
      case "dns_failure":
        return {
          title: t.errDnsFailureTitle(e.host),
          detail: e.message,
          failureGroup: "network",
          retryable: true,
        };
      case "tls_failure":
        return {
          title: t.errTlsFailureTitle(e.host),
          detail: e.message,
          failureGroup: "network",
          retryable: true,
        };
      case "rate_limited":
        return {
          title: t.errRateLimitedTitle,
          detail: e.message,
          code: "RATE_LIMITED",
          failureGroup: "network",
          retryable: true,
        };
      case "access_restricted":
        return {
          title: t.errAccessRestrictedTitle(e.host, e.status),
          detail: e.message,
          code: e.status === 401 ? "LOGIN_REQUIRED" : "ACCESS_DENIED",
          failureGroup: "access_permission",
        };
      case "api_failure":
        return {
          title: t.errApiFailureTitle(e.service),
          detail: e.message,
          code: "UNSUPPORTED_API_FORMAT",
          failureGroup: "unsupported_format",
        };
      case "http_error":
        return {
          title: t.errHttpStatusTitle(e.status),
          detail: e.message,
          code: e.status >= 500 ? "SERVER_ERROR" : "UNKNOWN_SOURCE_ERROR",
          failureGroup: "network",
        };
      case "blocked":
        return {
          title: t.errBlockedTitle(e.host),
          detail: t.errBlockedDetail,
          blockedUrl: e.url,
          externalUrl: e.url,
          code: "VERIFICATION_REQUIRED",
          failureGroup: "access_permission",
          userInteractionRequired: true,
          browserReadingAvailable: true,
        };
      case "content_protected":
        return {
          title: t.errContentProtectedTitle(e.host),
          detail: t.errContentProtectedDetail,
          externalUrl: e.url,
          code: "DRM_PROTECTED_CONTENT",
          failureGroup: "access_permission",
          userInteractionRequired: true,
          browserReadingAvailable: true,
        };
      case "missing_metadata":
        return {
          title: t.errMissingMetadataTitle,
          detail: e.message,
          code: "SOURCE_DETECTION_FAILED",
          failureGroup: "source_detection",
        };
      case "not_recognized":
        return {
          title: t.errNotRecognizedTitle,
          detail: `${t.errNotRecognizedDetail} (${e.message})`,
          code: "SOURCE_DETECTION_FAILED",
          failureGroup: "source_detection",
        };
      case "missing_images":
        return {
          title: t.errMissingImagesTitle,
          detail: e.message,
          code: "CHAPTER_CONTENT_NOT_LOADED",
          failureGroup: "image_extraction",
          retryable: true,
        };
      case "invalid_image_format":
        return {
          title: t.errInvalidImageTitle,
          detail: e.message,
          code: "UNSUPPORTED_IMAGE_FORMAT",
          failureGroup: "unsupported_format",
        };
      case "corrupted_data":
        return {
          title: t.errCorruptedDataTitle,
          detail: e.message,
          code: "IMAGE_DECODE_FAILED",
          failureGroup: "image_extraction",
          retryable: true,
        };
      case "encrypted_archive":
        return {
          title: t.errEncryptedArchiveTitle,
          detail: e.message,
          code: "DRM_PROTECTED_CONTENT",
          failureGroup: "access_permission",
        };
      case "unsupported_format":
        return {
          title: t.errUnsupportedFormatTitle,
          detail: e.message,
          code: "UNSUPPORTED_IMAGE_FORMAT",
          failureGroup: "unsupported_format",
        };
      case "network":
        return {
          title: t.errNetworkTitle,
          detail: e.message,
          failureGroup: "network",
          retryable: true,
        };
      case "not_found":
        return {
          title: t.errNotFoundTitle,
          detail: e.message,
          code: "CHAPTER_NOT_FOUND",
          failureGroup: "chapter_identification",
        };
      case "db":
      case "internal":
        return {
          title: t.errAppTitle,
          detail: e.message,
        };
    }
  }
  const fallbackDetail =
    err instanceof Error
      ? err.message.trim()
      : typeof err === "string"
        ? err.trim()
        : "";
  return {
    title: t.errGenericTitle,
    detail: fallbackDetail || t.errGenericTitle,
  };
}

/** Returns `true` when a resolved chapter payload is access-locked/wait-free with zero readable pages. */
export function isChapterAccessLocked(chapter: ChapterView | null | undefined): boolean {
  if (!chapter) return false;
  return (
    chapter.images.length === 0 &&
    (chapter.accessState === "locked" || chapter.accessState === "wait_free")
  );
}

/** Returns `true` when a formatted error specifically indicates a paywall or subscription lock. */
export function isPaywallAppError(err: FormattedAppError | null | undefined): boolean {
  return Boolean(err && err.code === "PAYWALL_OR_SUBSCRIPTION_REQUIRED");
}

/** Formats structured extension/repository import errors into localized, brand-agnostic UI copy. */
export function formatExtensionError(err: unknown, lang: Language = "en"): FormattedAppError {
  const t = getDict(lang);
  if (typeof err === "object" && err !== null && "kind" in err) {
    const e = err as ExtensionError;
    switch (e.kind) {
      case "invalid_or_unsupported": {
        return {
          title: t.extErrInvalidTitle,
          detail: t.extErrInvalidDetail,
        };
      }
      case "unsupported_host_os":
        return {
          title: t.extErrUnsupportedOsTitle,
          detail: t.extErrUnsupportedOsDetail,
        };
      case "network":
        return {
          title: t.extErrNetworkTitle,
          detail: lang === "en" && e.message?.trim() ? e.message.trim() : t.errNetworkTitle,
          retryable: true,
        };
      case "not_found":
        return {
          title: t.errNotFoundTitle,
          detail: lang === "en" && e.message?.trim() ? e.message.trim() : t.errNotFoundTitle,
        };
      case "db":
      case "internal":
        return {
          title: t.errAppTitle,
          detail: lang === "en" && e.message?.trim() ? e.message.trim() : t.errAppTitle,
        };
    }
  }
  return formatAppError(err, lang);
}

export const api = {
  resolveUrl: (url: string) => invoke<ResolveResponse>("resolve_url", { url }),
  lookupMangaByUrl: (url: string) =>
    invoke<LocalMangaLookup | null>("lookup_manga_by_url", { url }),
  getManga: (id: number) => invoke<MangaView>("get_manga", { id }),
  refreshManga: (id: number) => invoke<MangaView>("refresh_manga", { id }),
  openManualVerification: (url: string) =>
    invoke<void>("open_manual_verification", { url }),
  openBrowserLoginSession: (url: string) =>
    invoke<BrowserAuthOutcome>("open_browser_login_session", { url }),
  getChapter: (url: string, mangaId?: number | null, priority?: ChapterLoadPriority) =>
    invoke<ChapterView>("get_chapter", { url, mangaId: mangaId ?? null, priority: priority ?? "primary" }),
  getChapterStream: (
    url: string,
    mangaId?: number | null,
    onEvent?: (ev: ChapterLoadEvent) => void,
    priority?: ChapterLoadPriority
  ) => {
    const channel = new Channel<ChapterLoadEvent>();
    if (onEvent) {
      channel.onmessage = onEvent;
    }
    return invoke<ChapterView>("get_chapter_stream", {
      url,
      mangaId: mangaId ?? null,
      priority: priority ?? "primary",
      onEvent: channel,
    });
  },
  cancelChapterFetch: () => invoke<void>("cancel_chapter_fetch"),
  saveProgress: (
    mangaId: number,
    chapterUrl: string,
    chapterName: string,
    scrollRatio: number,
    pageIndex = 0
  ) =>
    invoke<void>("save_progress", {
      mangaId,
      chapterUrl,
      chapterName,
      scrollRatio,
      pageIndex,
    }),
  getLastReadingDestination: () =>
    invoke<LastReadingDestination | null>("get_last_reading_destination"),
  markRead: (mangaId: number, chapterUrl: string) =>
    invoke<void>("mark_read", { mangaId, chapterUrl }),
  listHistory: () => invoke<HistoryItemView[]>("list_history"),
  removeHistory: (mangaId: number) => invoke<void>("remove_history", { mangaId }),
  clearHistory: () => invoke<void>("clear_history"),

  toggleBookmark: (mangaId: number) => invoke<boolean>("toggle_bookmark", { mangaId }),
  listBookmarks: (sort: BookmarkSort = "newest") =>
    invoke<BookmarkItemView[]>("list_bookmarks", { sort }),
  setMangaHidden: (mangaId: number, action: HideAction) =>
    invoke<boolean>("set_manga_hidden", { mangaId, action }),
  listHiddenManga: () => invoke<HiddenMangaView[]>("list_hidden_manga"),
  deleteMangaPermanently: (mangaId: number) =>
    invoke<void>("delete_manga_permanently", { mangaId }),
  setMangaReaderOverride: (mangaId: number, overrideMode: ReaderModeOverride) =>
    invoke<void>("set_manga_reader_override", { mangaId, overrideMode }),
  setMangaReaderSettings: (mangaId: number, readerSettings: ReaderSettings | null) =>
    invoke<ReaderSettings | null>("set_manga_reader_settings", { mangaId, readerSettings }),
  markMangaDetectedWebtoon: (mangaId: number) =>
    invoke<void>("mark_manga_detected_webtoon", { mangaId }),
  readClipboardText: () => invoke<string | null>("read_clipboard_text"),
  openExternalUrl: (url: string) => invoke<void>("open_external_url", { url }),

  listNotifications: () => invoke<NotificationItemView[]>("list_notifications"),
  markNotificationRead: (id: number) => invoke<void>("mark_notification_read", { id }),
  markAllNotificationsRead: () => invoke<void>("mark_all_notifications_read"),
  deleteNotification: (id: number) => invoke<void>("delete_notification", { id }),
  clearNotifications: () => invoke<void>("clear_notifications"),

  checkUpdatesNow: () => invoke<UpdateSummary>("check_updates_now"),
  cancelUpdatesCheck: () => invoke<number>("cancel_update_check"),
  getSettings: () => invoke<Settings>("get_settings"),
  setSettings: (settings: Settings) => invoke<Settings>("set_settings", { settings }),
  resetSettingsSection: (section: SettingsSection) =>
    invoke<Settings>("reset_settings_section", { section }),
  resetAllSettings: () => invoke<Settings>("reset_all_settings"),
  getPlatform: () => invoke<"windows" | "android" | "other">("get_platform"),
  getDeviceEnv: () => invoke<DeviceEnvInfo>("get_device_env"),
  setOrientationLock: (mode: OrientationLockMode) =>
    invoke<OrientationLockReply>("set_orientation_lock", { mode }),
  setImmersive: (enabled: boolean) => invoke<void>("set_immersive", { enabled }),
  setKeepScreenOn: (enabled: boolean) => invoke<void>("set_keep_screen_on", { enabled }),
  checkNotificationPermission: () =>
    invoke<NotificationPermissionInfo>("check_notification_permission"),
  requestNotificationPermission: () =>
    invoke<NotificationPermissionInfo>("request_notification_permission"),

  upsertReaderSession: (
    mangaId: number,
    chapterUrl: string,
    chapterName: string,
    scrollRatio: number,
    pageIndex: number,
    readingMode: string
  ) =>
    invoke<void>("upsert_reader_session", {
      mangaId,
      chapterUrl,
      chapterName,
      scrollRatio,
      pageIndex,
      readingMode,
    }),
  clearReaderSession: () => invoke<void>("clear_reader_session"),
  getCrashRecoverySession: () =>
    invoke<CrashRecoverySession | null>("get_crash_recovery_session"),

  logClientError: (entry: NewDiagnosticLog) => invoke<number>("log_client_error", { entry }),
  listDiagnosticLogs: (limit = 100) =>
    invoke<DiagnosticLogEntry[]>("list_diagnostic_logs", { limit }),
  clearDiagnosticLogs: () => invoke<void>("clear_diagnostic_logs"),
  exportDiagnosticLogs: () => invoke<string>("export_diagnostic_logs"),
  saveDiagnosticLogsFile: () => invoke<SavedDiagnosticFile>("save_diagnostic_logs_file"),

  getNetworkProviders: () => invoke<NetworkProviderInfo[]>("get_network_providers"),
  testDohProvider: (config: DohConfig) => invoke<DohTestResult>("test_doh_provider", { config }),
  testProxy: (endpoint: ProxyEndpoint, testUrl?: string | null) =>
    invoke<ProxyTestResult>("test_proxy", { endpoint, testUrl: testUrl ?? null }),

  syncGetStatus: () => invoke<SyncStatusView>("sync_get_status"),
  syncStartSender: (mode: SyncSenderMode) => invoke<SyncStatusView>("sync_start_sender", { mode }),
  syncCancel: () => invoke<SyncStatusView>("sync_cancel"),
  syncHostRespond: (decision: SyncDecision) =>
    invoke<SyncStatusView>("sync_host_respond", { decision }),
  syncConnectQr: (qrPayload: string) =>
    invoke<SyncStatusView>("sync_connect_qr", { qrPayload }),
  syncConnectPin: (pin: string, manualAddr?: string | null) =>
    invoke<SyncStatusView>("sync_connect_pin", { pin, manualAddr: manualAddr ?? null }),
  syncReceiverConfirm: (decision: SyncDecision) =>
    invoke<SyncStatusView>("sync_receiver_confirm", { decision }),

  getAppVersion: () => invoke<string>("get_app_version"),
  getCachedAppRelease: () => invoke<AppReleaseInfo | null>("get_cached_app_release"),
  checkAppRelease: () => invoke<AppReleaseInfo>("check_app_release"),
  openReleaseUrl: (url: string) => invoke<void>("open_release_url", { url }),
  downloadAndInstallUpdate: () => invoke<InstallUpdateOutcome>("download_and_install_update"),
  cacheInfo: () => invoke<CacheInfo>("cache_info"),
  listCacheBySource: () => invoke<CacheSourceStats[]>("list_cache_by_source"),
  listCacheByManga: () => invoke<CacheMangaStats[]>("list_cache_by_manga"),
  clearCacheBySource: (site: string) => invoke<CacheInfo>("clear_cache_by_source", { site }),
  clearCacheByManga: (mangaId: number) => invoke<CacheInfo>("clear_cache_by_manga", { mangaId }),
  purgeChapterPageCache: (mangaId: number, chapterUrl: string) =>
    invoke<CacheInfo>("purge_chapter_page_cache", { mangaId, chapterUrl }),
  purgeMangaPageCache: (mangaId: number) =>
    invoke<CacheInfo>("purge_manga_page_cache", { mangaId }),
  purgeAllPageCache: () => invoke<CacheInfo>("purge_all_page_cache"),
  clearImageCache: () => invoke<CacheInfo>("clear_image_cache"),

  listSavedSources: (filter: VisibilityFilter = "main_only") =>
    invoke<SavedSourceView[]>("list_saved_sources", { filter }),
  addSavedSource: (
    url: string,
    displayName?: string | null,
    placement: SourcePlacement = "auto"
  ) =>
    invoke<SavedSourceView>("add_saved_source", {
      url,
      displayName: displayName ?? null,
      placement,
    }),
  updateSavedSource: (
    id: number,
    patch: {
      displayName?: string | null;
      baseUrl?: string | null;
      isEnabled?: boolean | null;
      visibility?: VisibilityPatch;
    }
  ) =>
    invoke<SavedSourceView>("update_saved_source", {
      id,
      displayName: patch.displayName ?? null,
      baseUrl: patch.baseUrl ?? null,
      isEnabled: patch.isEnabled ?? null,
      visibility: patch.visibility ?? "unchanged",
    }),
  deleteSavedSource: (id: number) => invoke<void>("delete_saved_source", { id }),
  browseSavedSource: (
    sourceId: number,
    query?: string | null,
    page = 1,
    filters?: CatalogFilterQuery | null,
    forceRefresh = false
  ) =>
    invoke<CatalogPageView>("browse_saved_source", {
      sourceId,
      query: query ?? null,
      filters: filters ?? null,
      page,
      forceRefresh,
    }),
  browseCatalogUrl: (
    url: string,
    page = 1,
    filters?: CatalogFilterQuery | null,
    forceRefresh = false
  ) =>
    invoke<CatalogPageView>("browse_catalog_url", {
      url,
      filters: filters ?? null,
      page,
      forceRefresh,
    }),
  getWebFilterSchema: (params: { sourceId?: number | null; url?: string | null }) =>
    invoke<SiteFilterSchema>("get_web_filter_schema", {
      sourceId: params.sourceId ?? null,
      url: params.url ?? null,
    }),
  searchSavedSources: (query: string, filter: VisibilityFilter = "main_only") =>
    invoke<MultiSourceSearchResponse>("search_saved_sources", { query, filter }),
  searchSavedSourcesStream: (
    query: string,
    filter: VisibilityFilter = "main_only",
    onEvent?: (ev: SourceSearchStreamEvent) => void
  ) => {
    const channel = new Channel<SourceSearchStreamEvent>();
    if (onEvent) {
      channel.onmessage = onEvent;
    }
    return invoke<MultiSourceSearchResponse>("search_saved_sources_stream", {
      query,
      filter,
      onEvent: channel,
    });
  },

  pickAndImportCbz: (targetMangaId?: number | null) =>
    invoke<MangaView | null>("pick_and_import_cbz", {
      targetMangaId: targetMangaId ?? null,
    }),
  importCbzPaths: (paths: string[], targetMangaId?: number | null) =>
    invoke<MangaView>("import_cbz_paths", {
      paths,
      targetMangaId: targetMangaId ?? null,
    }),
  importCbzBrowserFiles: async (
    files: File[],
    targetMangaId?: number | null
  ): Promise<MangaView> => {
    const CHUNK_BYTES = 512 * 1024;
    const uploadIds: string[] = [];
    try {
      for (const file of files) {
        const uploadName =
          file.webkitRelativePath && file.webkitRelativePath.trim().length > 0
            ? file.webkitRelativePath
            : file.name;
        const uploadId = await invoke<string>("begin_cbz_upload", { filename: uploadName });
        uploadIds.push(uploadId);
        let offset = 0;
        while (offset < file.size) {
          const slice = file.slice(offset, offset + CHUNK_BYTES);
          const buf = new Uint8Array(await slice.arrayBuffer());
          let binary = "";
          for (let i = 0; i < buf.length; i += 0x8000) {
            binary += String.fromCharCode(...buf.subarray(i, i + 0x8000));
          }
          await invoke<void>("append_cbz_chunk", {
            uploadId,
            chunkBase64: btoa(binary),
          });
          offset += CHUNK_BYTES;
        }
      }
      return await invoke<MangaView>("finish_cbz_upload", {
        uploadIds,
        targetMangaId: targetMangaId ?? null,
      });
    } catch (err) {
      for (const uploadId of uploadIds) {
        void invoke<void>("discard_tachibk_upload", { uploadId }).catch(() => {});
      }
      throw err;
    }
  },

  detectTachibkPaths: (paths: string[]) => invoke<string[]>("detect_tachibk_paths", { paths }),
  previewTachibkBackup: (path: string) =>
    invoke<TachibkBackupPreview>("preview_tachibk_backup", { path }),
  previewTachibkUpload: (uploadId: string) =>
    invoke<TachibkBackupPreview>("preview_tachibk_upload", { uploadId }),
  discardTachibkUpload: (uploadId: string) =>
    invoke<void>("discard_tachibk_upload", { uploadId }),
  importTachibkBackup: (request: TachibkImportRequest) =>
    invoke<TachibkImportReport>("import_tachibk_backup", { request }),
  uploadTachibkBrowserFile: async (file: File): Promise<TachibkBackupPreview> => {
    const CHUNK_BYTES = 512 * 1024;
    const uploadId = await invoke<string>("begin_cbz_upload", { filename: file.name });
    try {
      let offset = 0;
      while (offset < file.size) {
        const slice = file.slice(offset, offset + CHUNK_BYTES);
        const buf = new Uint8Array(await slice.arrayBuffer());
        let binary = "";
        for (let i = 0; i < buf.length; i += 0x8000) {
          binary += String.fromCharCode(...buf.subarray(i, i + 0x8000));
        }
        await invoke<void>("append_cbz_chunk", {
          uploadId,
          chunkBase64: btoa(binary),
        });
        offset += CHUNK_BYTES;
      }
      return await invoke<TachibkBackupPreview>("preview_tachibk_upload", { uploadId });
    } catch (err) {
      void invoke<void>("discard_tachibk_upload", { uploadId }).catch(() => {});
      throw err;
    }
  },

  buildFeedbackReport: (request: FeedbackReportRequest) =>
    invoke<FormattedFeedbackReport>("build_feedback_report", { request }),
  saveFeedbackReportFile: (request: FeedbackReportRequest) =>
    invoke<SavedDiagnosticFile>("save_feedback_report_file", { request }),

  rtmagaBackupExport: (
    selection: BackupBlockSelection,
    onProgress?: (ev: BackupProgressEvent) => void
  ) => {
    const channel = new Channel<BackupProgressEvent>();
    if (onProgress) {
      channel.onmessage = onProgress;
    }
    return invoke<BackupExportResult>("rtmaga_backup_export", {
      selection,
      onProgress: channel,
    });
  },
  rtmagaBackupPickPreview: () => invoke<BackupPreviewView | null>("rtmaga_backup_pick_preview"),
  rtmagaBackupPreviewPath: (filePath: string) =>
    invoke<BackupPreviewView>("rtmaga_backup_preview_path", { filePath }),
  rtmagaBackupDiscardTemp: (filePath: string) =>
    invoke<void>("rtmaga_backup_discard_temp", { filePath }),
  rtmagaBackupImport: (
    filePath: string,
    mode: BackupImportMode,
    isTempFile: boolean,
    onProgress?: (ev: BackupProgressEvent) => void
  ) => {
    const channel = new Channel<BackupProgressEvent>();
    if (onProgress) {
      channel.onmessage = onProgress;
    }
    return invoke<BackupImportReport>("rtmaga_backup_import", {
      filePath,
      mode,
      isTempFile,
      onProgress: channel,
    });
  },

  downloadReaderImage: (token: string, mangaTitle?: string | null, pageIndex?: number | null) =>
    invoke<SavedImageOutcome>("download_reader_image", {
      token,
      mangaTitle: mangaTitle ?? null,
      pageIndex: pageIndex ?? null,
    }),
  setMangaCoverFromPage: (mangaId: number, token: string) =>
    invoke<SetCoverOutcome>("set_manga_cover_from_page", { mangaId, token }),
  detectChapterLayout: (mangaId: number, pageTokens: string[]) =>
    invoke<LayoutDetectionResult>("detect_chapter_layout", { mangaId, pageTokens }),

  aiGetStatus: () => invoke<AiStatusView>("ai_get_status"),
  aiSetTier: (tier: TranslationModelTier) => invoke<AiStatusView>("ai_set_tier", { tier }),
  aiDownloadTier2: (onProgress?: (ev: AiDownloadProgressEvent) => void) => {
    const channel = new Channel<AiDownloadProgressEvent>();
    if (onProgress) {
      channel.onmessage = onProgress;
    }
    return invoke<AiStatusView>("ai_download_tier2", { onProgress: channel });
  },
  aiDownloadNmtPacks: (packIds: string[], onProgress?: (ev: AiDownloadProgressEvent) => void) => {
    const channel = new Channel<AiDownloadProgressEvent>();
    if (onProgress) {
      channel.onmessage = onProgress;
    }
    return invoke<AiStatusView>("ai_download_nmt_packs", { packIds, onProgress: channel });
  },
  aiDeleteNmtPack: (packId: string) => invoke<AiStatusView>("ai_delete_nmt_pack", { packId }),
  aiPauseDownload: () => invoke<AiStatusView>("ai_pause_download"),
  aiCancelDownload: () => invoke<AiStatusView>("ai_cancel_download"),
  aiDeleteTier2: () => invoke<AiStatusView>("ai_delete_tier2"),
  aiTranslatePage: (
    params: {
      pageToken: string;
      targetLang: string;
      detectOnly?: boolean | null;
      generation?: number | null;
      focusY?: number | null;
      seriesId?: number | null;
      chapterId?: string | null;
      pageIndex?: number | null;
      layout?: ReadingLayoutMode | null;
      engineOverride?: TranslationEngine | null;
      forceRefresh?: boolean | null;
    },
    onProgress?: (partial: PageAiResultView) => void
  ) => {
    const channel = new Channel<PageAiResultView>();
    if (onProgress) {
      channel.onmessage = onProgress;
    }
    return invoke<PageAiResultView>("ai_translate_page", {
      pageToken: params.pageToken,
      targetLang: params.targetLang,
      detectOnly: params.detectOnly ?? null,
      generation: params.generation ?? null,
      focusY: params.focusY ?? null,
      seriesId: params.seriesId ?? null,
      chapterId: params.chapterId ?? null,
      pageIndex: params.pageIndex ?? null,
      layout: params.layout ?? null,
      engineOverride: params.engineOverride ?? null,
      forceRefresh: params.forceRefresh ?? null,
      onProgress: channel,
    });
  },
  aiCancelJobs: () => invoke<number>("ai_cancel_jobs"),
  aiHardUnloadAndPurge: () => invoke<AiStatusView>("ai_hard_unload_and_purge"),
  aiSetEngine: (engine: TranslationEngine) => invoke<AiStatusView>("ai_set_engine", { engine }),
  aiGetSeriesContext: (seriesId: number) =>
    invoke<SeriesContextView | null>("ai_get_series_context", { seriesId }),
  aiSaveSeriesContext: (seriesId: number, mainContext: string, contextLocked?: boolean | null) =>
    invoke<SeriesContextView>("ai_save_series_context", {
      seriesId,
      mainContext,
      contextLocked: contextLocked ?? null,
    }),
  aiRescanSeriesContext: (seriesId: number, rawDescription?: string | null) =>
    invoke<SeriesContextView>("ai_rescan_series_context", {
      seriesId,
      rawDescription: rawDescription ?? null,
    }),
  aiListGlossary: (seriesId: number, approvedOnly?: boolean | null) =>
    invoke<GlossaryEntryView[]>("ai_list_glossary", {
      seriesId,
      approvedOnly: approvedOnly ?? null,
    }),
  aiUpsertGlossaryEntry: (params: {
    seriesId: number;
    chapId: string;
    charId: string;
    rawName: string;
    translatedName: string;
    pronouns: string;
    note: string;
    approved: boolean;
  }) => invoke<GlossaryEntryView>("ai_upsert_glossary_entry", params),
  aiDeleteGlossaryEntry: (seriesId: number, id: number) =>
    invoke<boolean>("ai_delete_glossary_entry", { seriesId, id }),

  listExtensionRepos: () => invoke<ExtensionRepoView[]>("list_extension_repos"),
  addExtensionRepo: (url: string, name?: string | null) =>
    invoke<ExtensionRepoView>("add_extension_repo", { url, name: name ?? null }),
  refreshExtensionRepo: (id: number) =>
    invoke<ExtensionRepoView>("refresh_extension_repo", { id }),
  removeExtensionRepo: (id: number) => invoke<void>("remove_extension_repo", { id }),
  listInstalledExtensions: () => invoke<InstalledExtensionView[]>("list_installed_extensions"),
  importExtensionFromUrl: (url: string, repoId?: number | null) =>
    invoke<InstalledExtensionView>("import_extension_from_url", {
      url,
      repoId: repoId ?? null,
    }),
  importExtensionFromFile: (params: {
    path?: string | null;
    fileName?: string | null;
    bytesBase64?: string | null;
  }) =>
    invoke<InstalledExtensionView>("import_extension_from_file", {
      path: params.path ?? null,
      fileName: params.fileName ?? null,
      bytesBase64: params.bytesBase64 ?? null,
    }),
  importExtensionBrowserFile: async (file: File): Promise<InstalledExtensionView> => {
    const buf = new Uint8Array(await file.arrayBuffer());
    let binary = "";
    for (let i = 0; i < buf.length; i += 0x8000) {
      binary += String.fromCharCode(...buf.subarray(i, i + 0x8000));
    }
    return invoke<InstalledExtensionView>("import_extension_from_file", {
      path: null,
      fileName: file.name,
      bytesBase64: btoa(binary),
    });
  },
  setExtensionEnabled: (id: number, enabled: boolean) =>
    invoke<InstalledExtensionView>("set_extension_enabled", { id, enabled }),
  removeInstalledExtension: (id: number) =>
    invoke<void>("remove_installed_extension", { id }),
  extensionCatalog: (extensionId: number, page = 1) =>
    invoke<ExtensionCatalogPage>("extension_catalog", { extensionId, page }),
  extensionSearch: (extensionId: number, query: string, page = 1) =>
    invoke<ExtensionCatalogPage>("extension_search", { extensionId, query, page }),
  extensionMangaDetails: (extensionId: number, mangaId: string) =>
    invoke<ExtensionMangaDetails>("extension_manga_details", { extensionId, mangaId }),
  extensionChapters: (extensionId: number, mangaId: string) =>
    invoke<ExtensionChapterEntry[]>("extension_chapters", { extensionId, mangaId }),
  extensionPages: (extensionId: number, chapterId: string) =>
    invoke<ExtensionPageItem[]>("extension_pages", { extensionId, chapterId }),
  unloadIdleExtensionRuntimes: (maxIdleSecs?: number | null) =>
    invoke<number>("unload_idle_extension_runtimes", { maxIdleSecs: maxIdleSecs ?? null }),

  updateReadingProgressNotification: (input: ReadingProgressNotificationInput) =>
    invoke<ReadingNotificationShowResult>("update_reading_progress_notification", { input }),
  dismissReadingProgressNotification: () =>
    invoke<void>("dismiss_reading_progress_notification"),
  takePendingReadingNotificationAction: () =>
    invoke<ReadingNotificationDeepLink | null>("take_pending_reading_notification_action"),

  saveFlexCardMedia: (packedEnvelope: Uint8Array | ArrayBuffer) =>
    invoke<FlexCardMediaSaveResult>("save_flex_card_media", packedEnvelope),
  copyFlexCardToClipboard: (packedEnvelope: Uint8Array | ArrayBuffer) =>
    invoke<FlexCardClipboardResult>("copy_flex_card_to_clipboard", packedEnvelope),
  shareFlexCardMedia: (packedEnvelope: Uint8Array | ArrayBuffer) =>
    invoke<FlexCardShareResult>("share_flex_card_media", packedEnvelope),

  onAiDownloadProgress: (cb: (ev: AiDownloadProgressEvent) => void): Promise<UnlistenFn> =>
    listen<AiDownloadProgressEvent>("ai://download-progress", (e) => cb(e.payload)),

  onUpdatesFound: (cb: (found: FoundUpdate[]) => void): Promise<UnlistenFn> =>
    listen<FoundUpdate[]>("updates://found", (e) => cb(e.payload)),
  onUpdatesProgress: (cb: (p: UpdateProgress) => void): Promise<UnlistenFn> =>
    listen<UpdateProgress>("updates://progress", (e) => cb(e.payload)),
  onNotificationsUpdated: (cb: (count: number) => void): Promise<UnlistenFn> =>
    listen<number>("notifications://updated", (e) => cb(e.payload)),
  onSettingsChanged: (cb: (s: Settings) => void): Promise<UnlistenFn> =>
    listen<Settings>("settings://changed", (e) => cb(e.payload)),
  onAppReleaseAvailable: (cb: (info: AppReleaseInfo) => void): Promise<UnlistenFn> =>
    listen<AppReleaseInfo>("app://release-available", (e) => cb(e.payload)),
  onUpdateDownloadProgress: (cb: (p: UpdateDownloadProgress) => void): Promise<UnlistenFn> =>
    listen<UpdateDownloadProgress>("app://update-download-progress", (e) => cb(e.payload)),
  onSyncStateChanged: (cb: (s: SyncStatusView) => void): Promise<UnlistenFn> =>
    listen<SyncStatusView>("sync://state-changed", (e) => cb(e.payload)),
};
