import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { parseFetchFailure, resolveNetworkBlockedCopy } from "./fetchFailureModel";
import { FETCH_FAILURE_STRINGS } from "./fetchFailureStrings";
import { getDict } from "./i18n";
import type {
  ChallengeSessionReply,
  ImportMangaResult,
  ReaderWebViewLabels,
  WebViewReaderOutcome,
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
  CacheInfo,
  CacheMangaStats,
  CacheSourceStats,
  CatalogFilterQuery,
  CatalogPageView,
  ChapterLoadEvent,
  ChapterLoadPriority,
  ChapterReadyCheckView,
  ChapterView,
  CrashRecoverySession,
  DeviceEnvInfo,
  DiagnosticLogEntry,
  DirectUrlImportOutcome,
  DohConfig,
  DohTestResult,
  ExtensionCatalogPage,
  ExtensionChapterEntry,
  ExtensionError,
  ExtensionMangaDetails,
  ExtensionRepoView,
  ExtractionJobSummary,
  FeedbackReportRequest,
  FormattedAppError,
  FormattedFeedbackReport,
  FoundUpdate,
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
  PickedBackgroundPreview,
  ProxyEndpoint,
  ProxyTestResult,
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
  UpdateDownloadProgress,
  UpdateProgress,
  UpdateSummary,
  VisibilityFilter,
  VisibilityPatch,
} from "./types";

export interface ImgProxyOptions {

  full?: boolean;

  priority?: "high" | "prefetch";

  bust?: number;
}

function usesHttpLocalhostScheme(env?: {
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
  if (platform === "android") return true;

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
  return /android/i.test(ua);
}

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
  const structured = parseFetchFailure(err);
  if (structured) {
    switch (structured.kind) {
      case "networkBlocked": {
        const copy = resolveNetworkBlockedCopy(structured);
        return {
          title: copy.title,
          detail: copy.body,
          externalUrl: structured.url,
          retryable: true,
        };
      }
      case "challenge":
        return {
          title: FETCH_FAILURE_STRINGS.challengeTitle,
          detail: FETCH_FAILURE_STRINGS.challengePrompt,
          blockedUrl: structured.url,
          externalUrl: structured.url,
          userInteractionRequired: true,
          retryable: true,
        };
      case "canvasProtected":
        return {
          title: FETCH_FAILURE_STRINGS.canvasTitle,
          detail: FETCH_FAILURE_STRINGS.canvasPrompt,
          externalUrl: structured.url,
          browserReadingAvailable: true,
          retryable: true,
        };
      case "metadataMissing":
        return {
          title: FETCH_FAILURE_STRINGS.otherErrorTitle,
          detail: structured.title || structured.url,
        };
      case "other":
        if (structured.is_offline) {
          return {
            title: FETCH_FAILURE_STRINGS.offlineTitle,
            detail: FETCH_FAILURE_STRINGS.offlineBody,
            retryable: true,
          };
        }
        if (structured.is_timeout) {
          return {
            title: FETCH_FAILURE_STRINGS.timeoutTitle,
            detail: FETCH_FAILURE_STRINGS.timeoutBody,
            retryable: true,
          };
        }
        if (structured.webview_unavailable) {
          return {
            title: FETCH_FAILURE_STRINGS.webviewUnavailableTitle,
            detail: FETCH_FAILURE_STRINGS.webviewUnavailableBody,
            retryable: true,
          };
        }
        return {
          title: FETCH_FAILURE_STRINGS.otherErrorTitle,
          detail: structured.detail || structured.url,
          externalUrl: structured.url,
          retryable: true,
        };
    }
  }
  const t = getDict(lang);
  const isVi = lang === "vi";
  if (typeof err === "object" && err !== null && "kind" in err) {
    const e = err as AppError;
    const normalizedKind = typeof e.kind === "string" ? e.kind.trim().toLowerCase() : "";
    if (normalizedKind === "cancelled") {
      return {
        title: isVi ? "Tải chương bị gián đoạn" : "Chapter load interrupted",
        detail: isVi
          ? "Yêu cầu tải đã bị hủy trước khi hoàn tất. Nhấn Thử lại để tải tiếp."
          : "Request was cancelled before finishing. Tap Retry to reload.",
        code: "REQUEST_CANCELLED",
        failureGroup: "network",
        retryable: true,
      };
    }
    switch (e.kind) {
      case "source_failure": {
        const rep = e.report;
        const title =
          (isVi ? rep.titleVi : rep.titleEn) ?? rep.titleEn ?? rep.titleVi ?? t.errGenericTitle;
        const detail =
          (isVi ? rep.explanationVi : rep.explanationEn) ??
          rep.explanationEn ??
          rep.explanationVi ??
          e.message;
        const suggestedAction =
          (isVi ? rep.suggestedActionVi : rep.suggestedActionEn) ?? undefined;
        return {
          title,
          detail,
          reportId: rep.reportId ?? undefined,
          reasonCode: rep.reasonCode ?? undefined,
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
          code: "DNS_RESOLUTION_FAILED",
          failureGroup: "network",
          retryable: true,
        };
      case "tls_failure":
        return {
          title: t.errTlsFailureTitle(e.host),
          detail: e.message,
          code: "TLS_CONNECTION_FAILED",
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

export function isChapterAccessLocked(chapter: ChapterView | null | undefined): boolean {
  if (!chapter) return false;
  return (
    chapter.images.length === 0 &&
    (chapter.accessState === "locked" || chapter.accessState === "wait_free")
  );
}

export function isPaywallAppError(err: FormattedAppError | null | undefined): boolean {
  return Boolean(err && err.code === "PAYWALL_OR_SUBSCRIPTION_REQUIRED");
}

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
  importMangaFromUrl: (url: string) =>
    invoke<ImportMangaResult>("import_manga_from_url", { url }),
  cancelMangaDownload: (mangaId: number) =>
    invoke<void>("cancel_manga_download", { mangaId }),
  retryChapterDownload: (mangaId: number, chapterUrl: string) =>
    invoke<MangaView>("retry_chapter_download", { mangaId, chapterUrl }),
  getOfflineChapter: (
    mangaId: number,
    chapterUrl: string,
    cacheOnly?: boolean,
    requestSeq?: number,
  ) =>
    invoke<ChapterView>("get_offline_chapter", {
      mangaId,
      chapterUrl,
      cacheOnly,
      requestSeq,
    }),
  findLibraryMangaByUrl: (url: string) =>
    invoke<MangaView | null>("find_library_manga_by_url", { url }),
  getManga: (id: number) => invoke<MangaView>("get_manga", { id }),
  openManualVerification: (url: string) =>
    invoke<void>("open_manual_verification", { url }),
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
  renderQrSvg: (content: string) => invoke<string>("render_qr_svg", { content }),
  saveFlexcardImage: (pngBase64: string, title: string) =>
    invoke<SavedImageOutcome>("save_flexcard_image", { pngBase64, title }),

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
  importDirectUrlOrSource: (url: string) =>
    invoke<DirectUrlImportOutcome>("import_direct_url_or_source", { url }),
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

  updateReadingProgressNotification: (input: ReadingProgressNotificationInput) =>
    invoke<ReadingNotificationShowResult>("update_reading_progress_notification", { input }),
  dismissReadingProgressNotification: () =>
    invoke<void>("dismiss_reading_progress_notification"),
  takePendingReadingNotificationAction: () =>
    invoke<ReadingNotificationDeepLink | null>("take_pending_reading_notification_action"),

  pickCustomBackground: () => invoke<PickedBackgroundPreview>("pick_custom_background"),
  commitCustomBackgroundVideo: (stagingName: string, mimeType: string) =>
    invoke<Settings>("commit_custom_background_video", { stagingName, mimeType }),
  commitCustomBackgroundImage: (stagingName: string, croppedBase64?: string | null) =>
    invoke<Settings>("commit_custom_background_image", {
      stagingName,
      croppedBase64: croppedBase64 ?? null,
    }),
  discardStagedBackground: (stagingName?: string | null) =>
    invoke<void>("discard_staged_background", { stagingName: stagingName ?? null }),
  clearCustomBackground: () => invoke<Settings>("clear_custom_background"),

  openNetworkSettings: () => invoke<void>("open_network_settings"),
  solveHostChallenge: (url: string, cancelLabel: string) =>
    invoke<ChallengeSessionReply>("solve_host_challenge", { url, cancelLabel }),
  getHostReadMode: (url: string) => invoke<string | null>("get_host_read_mode", { url }),
  setHostReadMode: (url: string, mode: string) =>
    invoke<void>("set_host_read_mode", { url, mode }),
  clearHostReadMode: (url: string) => invoke<void>("clear_host_read_mode", { url }),
  openWebViewReader: (url: string, mangaId: number | null, labels: ReaderWebViewLabels) =>
    invoke<WebViewReaderOutcome>("open_webview_reader", { url, mangaId, labels }),
  recordWebViewReaderProgress: (mangaId: number, url: string, title: string) =>
    invoke<void>("record_webview_reader_progress", { mangaId, url, title }),

  startChapterExtraction: (mangaId: number, chapterUrl: string) =>
    invoke<ExtractionJobSummary>("start_chapter_extraction", { mangaId, chapterUrl }),
  cancelChapterExtraction: (jobId: string) =>
    invoke<boolean>("cancel_chapter_extraction", { jobId }),
  setExtractionNotifyOnDone: (jobId: string, notify: boolean) =>
    invoke<ExtractionJobSummary | null>("set_extraction_notify_on_done", { jobId, notify }),
  listActiveExtractionJobs: () =>
    invoke<ExtractionJobSummary[]>("list_active_extraction_jobs"),
  checkChapterReadyForRead: (mangaId: number, chapterUrl: string) =>
    invoke<ChapterReadyCheckView>("check_chapter_ready_for_read", { mangaId, chapterUrl }),
  updateReaderPrefetchWindow: (mangaId: number, chapterUrl: string) =>
    invoke<void>("update_reader_prefetch_window", { mangaId, chapterUrl }),
  reportReaderScrollRatio: (mangaId: number, chapterUrl: string, scrollRatio: number) =>
    invoke<void>("report_reader_scroll_ratio", { mangaId, chapterUrl, scrollRatio }),
  setReaderForegroundState: (foreground: boolean) =>
    invoke<void>("set_reader_foreground_state", { foreground }),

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
  onExtractionJobProgress: (cb: (job: ExtractionJobSummary) => void): Promise<UnlistenFn> =>
    listen<ExtractionJobSummary>("extraction-job-progress", (e) => cb(e.payload)),
  onExtractionJobDone: (cb: (job: ExtractionJobSummary) => void): Promise<UnlistenFn> =>
    listen<ExtractionJobSummary>("extraction-job-done", (e) => cb(e.payload)),
  onExtractionJobFailed: (cb: (job: ExtractionJobSummary) => void): Promise<UnlistenFn> =>
    listen<ExtractionJobSummary>("extraction-job-failed", (e) => cb(e.payload)),
};
