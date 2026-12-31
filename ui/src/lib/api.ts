import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { formatAiTranslateInternalError } from "./aiTranslateHelpers";
import { parseFetchFailure, resolveNetworkBlockedCopy } from "./fetchFailureModel";
import { getFetchFailureStrings, FETCH_FAILURE_STRINGS } from "./fetchFailureStrings";
import { getDict } from "./i18n";
import type {
  ChallengeSessionReply,
  HostAuthSessionSummary,
  HostLoginOutcome,
  ImportMangaResult,
  LoginWebViewLabels,
  ReaderWebViewLabels,
  WebViewReaderOutcome,
  AiCapabilitiesView,
  AppError,
  AppReleaseInfo,
  BackgroundPermissionsStatus,
  EntityType,
  GlossaryAction,
  GlossaryEntry,
  LocalModelAction,
  LocalNerModelStatus,
  LocalNmtModelsStatus,
  LocalOcrModelsStatus,
  LocalSlmAction,
  LocalSlmStatus,
  MangaTranslationPrefsView,
  PageRenderJson,
  ProviderModelsResult,
  ReadingDirection,
  TranslationEngineKind,
  UrlDiscoveryResponse,
  UrlDiscoveryStreamEvent,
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
  EngineLevelPreviewView,
  EngineTuneKind,
  EngineTuneStateView,
  PickerLabelsPayload,
  PickerSessionView,
  PickedElementSample,
  ReportWrongRunView,
  SavedFilterRule,
  StoppedEngineKind,
  ChapterReadyCheckView,
  ChapterView,
  CrashRecoverySession,
  DeviceEnvInfo,
  DiagnosticLogEntry,
  DohConfig,
  DohTestResult,
  ExtensionHistoryItemView,
  ExtensionRefreshMode,
  ExtensionUrlPreview,
  ExtractionJobSummary,
  FeedbackReportRequest,
  FormattedAppError,
  FormattedFeedbackReport,
  FoundUpdate,
  HiddenMangaView,
  HideAction,
  HistoryItemView,
  ImportExtensionSourcesResult,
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
  SelectedExtensionSourceInput,
  SetCoverOutcome,
  Settings,
  SettingsSection,
  SiteFilterSchema,
  SourceBarSubmitOutcome,
  SourcePlacement,
  SourceSearchStreamEvent,
  StorageMangaItemView,
  StorageOverviewView,
  StorageSourceItemView,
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
  const isVi = lang === "vi";
  const structured = parseFetchFailure(err);
  if (structured) {
    switch (structured.kind) {
      case "networkBlocked": {
        const copy = resolveNetworkBlockedCopy(structured);
        return {
          title: isVi ? copy.title : "Connection blocked by network",
          detail: isVi
            ? copy.body
            : copy.needsVpn
              ? "Your ISP is resetting connections (SNI/IP block). Turn on 1.1.1.1 WARP or a system VPN and retry."
              : "Your ISP is blocking DNS for this site. Enable Private DNS (one.one.one.one or dns.google) or a VPN and retry.",
          externalUrl: structured.url,
          retryable: true,
        };
      }
      case "loginRequired": {
        const str = getFetchFailureStrings(lang);
        return {
          title: structured.expired ? str.loginExpiredTitle : str.loginWarningTitle,
          detail: str.loginWarningBody,
          code: structured.expired ? "SESSION_EXPIRED" : "LOGIN_REQUIRED",
          externalUrl: structured.url,
          userInteractionRequired: true,
          retryable: true,
        };
      }
      case "paidContent": {
        const str = getFetchFailureStrings(lang);
        return {
          title: str.paidContentTitle,
          detail: str.paidContentBody,
          code: "PAYWALL_OR_SUBSCRIPTION_REQUIRED",
          externalUrl: structured.url,
          retryable: false,
        };
      }
      case "challenge":
        return {
          title: isVi ? FETCH_FAILURE_STRINGS.challengeTitle : "Security verification required",
          detail: isVi
            ? FETCH_FAILURE_STRINGS.challengePrompt
            : "This site requires human verification. Complete the captcha in the browser, then tap Done.",
          blockedUrl: structured.url,
          externalUrl: structured.url,
          userInteractionRequired: true,
          retryable: true,
        };
      case "canvasProtected":
        return {
          title: isVi ? FETCH_FAILURE_STRINGS.canvasTitle : "Canvas-protected viewer",
          detail: isVi
            ? FETCH_FAILURE_STRINGS.canvasPrompt
            : "This site protects pages with canvas rendering. Switch to reading inside the in-app WebView?",
          externalUrl: structured.url,
          browserReadingAvailable: true,
          retryable: true,
        };
      case "metadataMissing":
        return {
          title: isVi ? FETCH_FAILURE_STRINGS.otherErrorTitle : "Unable to load page",
          detail: structured.title || structured.url,
        };
      case "other":
        if (structured.is_offline) {
          return {
            title: isVi ? FETCH_FAILURE_STRINGS.offlineTitle : "No internet connection",
            detail: isVi
              ? FETCH_FAILURE_STRINGS.offlineBody
              : "No network connection detected. Check Wi-Fi or mobile data and retry.",
            retryable: true,
          };
        }
        if (structured.is_timeout) {
          return {
            title: isVi ? FETCH_FAILURE_STRINGS.timeoutTitle : "Connection timed out",
            detail: isVi
              ? FETCH_FAILURE_STRINGS.timeoutBody
              : "The connection to this site timed out. Tap Retry.",
            retryable: true,
          };
        }
        if (structured.webview_unavailable) {
          return {
            title: isVi ? FETCH_FAILURE_STRINGS.webviewUnavailableTitle : "WebView unavailable",
            detail: isVi
              ? FETCH_FAILURE_STRINGS.webviewUnavailableBody
              : "Android WebView is unavailable or encountered an error on this device.",
            retryable: true,
          };
        }
        return {
          title: isVi ? FETCH_FAILURE_STRINGS.otherErrorTitle : "Unable to load page",
          detail: structured.detail || structured.url,
          externalUrl: structured.url,
          retryable: true,
        };
    }
  }
  const t = getDict(lang);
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
      case "internal": {
        const msg = e.message || "";
        const aiErr = formatAiTranslateInternalError(msg, {
          apiKeyTitle: t.aiApiKeyLabel,
          translateTitle: t.aiTranslateTitle,
          missingApiKey: t.aiMissingApiKeyHint,
          invalidApiKey: t.aiInvalidApiKeyErr,
          providerForbidden: t.aiProviderForbiddenErr,
          insufficientCredits: t.aiInsufficientCreditsErr,
          modelNotFound: t.aiModelNotFoundErr,
          rateLimited: t.aiRateLimitedErr,
          networkError: t.aiNetworkErr,
        });
        if (aiErr) {
          return aiErr;
        }
        if (msg.includes("MODEL_DOWNLOAD_WIFI_REQUIRED")) {
          return {
            title: t.aiOfflinePacksTitle,
            detail: isVi
              ? "Đang bật chế độ chỉ tải qua Wi-Fi trong khi mạng hiện tại là dữ liệu di động/VPN. Đổi 'Mạng tải gói dịch' sang 'Mọi mạng' rồi thử lại."
              : "Wi-Fi only download is enabled on a metered/VPN network. Switch 'Model download network' to 'Any network' and retry.",
          };
        }
        if (msg.includes("MODEL_DOWNLOAD_OFFLINE")) {
          return {
            title: FETCH_FAILURE_STRINGS.offlineTitle,
            detail: FETCH_FAILURE_STRINGS.offlineBody,
          };
        }
        if (msg.includes("LOCAL_MODEL_NOT_DOWNLOADED")) {
          const rawPack = msg.split(":").slice(1).join(":").trim();
          const packLabel =
            rawPack === "mlkit_fast"
              ? "NMT Fast"
              : rawPack === "hymt3_18b"
                ? "Hy-MT3-1.8B"
                : rawPack === "qwen3_06b"
                  ? "Qwen3-0.6B"
                  : rawPack;
          return {
            title: t.aiOfflinePacksTitle,
            detail: packLabel ? t.aiMissingLocalPackHint(packLabel) : msg,
          };
        }
        if (msg.includes("LOCAL_NMT_OOM")) {
          return {
            title: t.aiOfflinePacksTitle,
            detail: isVi
              ? "Không đủ RAM để chạy mô hình này. Hãy chuyển sang NMT Fast hoặc Qwen3-0.6B rồi thử lại."
              : "Not enough RAM to run this local model. Switch to NMT Fast or Qwen3-0.6B and retry.",
          };
        }
        if (msg.includes("LOCAL_NMT_UNSUPPORTED_ABI")) {
          return {
            title: t.aiOfflinePacksTitle,
            detail: isVi
              ? "Mô hình cục bộ LiteRT-LM chỉ hỗ trợ thiết bị Android ARM64 thật (hãy dùng NMT Fast trên máy giả lập x86_64)."
              : "Local LiteRT-LM models require a native ARM64 Android device (use NMT Fast on x86_64 emulators).",
          };
        }
        if (msg.includes("INSUFFICIENT_STORAGE")) {
          return {
            title: t.aiOfflinePacksTitle,
            detail: isVi
              ? "Bộ nhớ trống không đủ để tải model AI cục bộ. Giải phóng thêm dung lượng rồi thử lại."
              : "Insufficient free storage to download the local AI model. Free up space and retry.",
          };
        }
        if (msg.includes("MODEL_HASH_MISMATCH")) {
          return {
            title: t.aiOfflinePacksTitle,
            detail: isVi
              ? "Tệp model tải về bị lỗi xác thực SHA-256. Nhấn Tải về để thử lại."
              : "Downloaded model failed SHA-256 integrity check. Tap Download to retry.",
          };
        }
        if (msg.includes("MODEL_DOWNLOAD_BUSY")) {
          return {
            title: t.aiOfflinePacksTitle,
            detail: isVi
              ? "Đang tải một gói model khác. Vui lòng đợi hoàn tất hoặc hủy tải trước."
              : "Another model pack is already downloading. Wait for it to finish or cancel it first.",
          };
        }
        if (msg.includes("OCR_GMS_UNAVAILABLE")) {
          return {
            title: t.aiTranslateTitle,
            detail: t.aiGmsUnavailableHint,
          };
        }
        return {
          title: t.errAppTitle,
          detail: msg,
        };
      }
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
  getBackgroundPermissionsStatus: () =>
    invoke<BackgroundPermissionsStatus>("get_background_permissions_status"),
  openBatteryOptimizationSettings: () =>
    invoke<boolean>("open_battery_optimization_settings"),
  setAppFrameRateCap: (targetFps: number) =>
    invoke<void>("set_app_frame_rate_cap", { targetFps }),
  getAndroidPowerSaveMode: () => invoke<boolean>("get_android_power_save_mode"),
  syncBackgroundUpdateSchedule: () => invoke<void>("sync_background_update_schedule"),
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
  storageOverview: () => invoke<StorageOverviewView>("storage_overview"),
  listStorageManga: () => invoke<StorageMangaItemView[]>("list_storage_manga"),
  listStorageSources: () => invoke<StorageSourceItemView[]>("list_storage_sources"),
  clearAllLibraryManga: () => invoke<StorageOverviewView>("clear_all_library_manga"),
  clearAllSavedSources: () => invoke<StorageOverviewView>("clear_all_saved_sources"),
  renderQrSvg: (content: string) => invoke<string>("render_qr_svg", { content }),
  saveFlexcardImage: (pngBase64: string, title: string) =>
    invoke<SavedImageOutcome>("save_flexcard_image", { pngBase64, title }),
  shareText: (title: string, text: string) => invoke<void>("share_text", { title, text }),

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
  cancelSavedSourcesSearch: (filter: VisibilityFilter = "main_only") =>
    invoke<void>("cancel_saved_sources_search", { filter }),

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

  submitSourceOrExtensionUrl: (
    url: string,
    placement: "auto" | "force_main" | "force_supplemental" = "force_main",
  ) =>
    invoke<SourceBarSubmitOutcome>("submit_source_or_extension_url", {
      url,
      placement,
    }),
  resolveExtensionUrl: (url: string, refreshMode: ExtensionRefreshMode = "refresh") =>
    invoke<ExtensionUrlPreview>("resolve_extension_url", {
      url,
      refreshMode,
    }),
  listExtensionUrlHistory: () =>
    invoke<ExtensionHistoryItemView[]>("list_extension_url_history"),
  openExtensionUrlHistory: (id: number, refreshMode: ExtensionRefreshMode = "cached") =>
    invoke<ExtensionUrlPreview>("open_extension_url_history", {
      id,
      refreshMode,
    }),
  deleteExtensionUrlHistory: (id: number) =>
    invoke<void>("delete_extension_url_history", { id }),
  importSelectedExtensionSources: (entries: SelectedExtensionSourceInput[]) =>
    invoke<ImportExtensionSourcesResult>("import_selected_extension_sources", {
      entries,
    }),

  updateReadingProgressNotification: (input: ReadingProgressNotificationInput) =>
    invoke<ReadingNotificationShowResult>("update_reading_progress_notification", { input }),
  syncReadingNotificationChannel: (channelName: string, channelDescription: string) =>
    invoke<void>("sync_reading_notification_channel", {
      input: { channelName, channelDescription },
    }),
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
  solveHostChallenge: (url: string, cancelLabel: string, doneLabel?: string) =>
    invoke<ChallengeSessionReply>("solve_host_challenge", {
      url,
      cancelLabel,
      doneLabel: doneLabel ?? null,
    }),
  confirmHostChallenge: (
    url: string,
    finalUrl?: string | null,
    userAgent?: string | null,
    expiresInSecs?: number | null
  ) =>
    invoke<void>("confirm_host_challenge", {
      url,
      finalUrl: finalUrl ?? null,
      userAgent: userAgent ?? null,
      expiresInSecs: expiresInSecs ?? null,
    }),
  openHostLogin: (url: string, labels?: LoginWebViewLabels) =>
    invoke<HostLoginOutcome>("open_host_login", {
      url,
      labels: labels ?? null,
    }),
  listHostLoginSessions: () => invoke<HostAuthSessionSummary[]>("list_host_login_sessions"),
  logoutHostLoginSession: (domain: string) =>
    invoke<HostAuthSessionSummary[]>("logout_host_login_session", { domain }),
  clearAllHostLoginSessions: () =>
    invoke<HostAuthSessionSummary[]>("clear_all_host_login_sessions"),
  getHostReadMode: (url: string) => invoke<string | null>("get_host_read_mode", { url }),
  setHostReadMode: (url: string, mode: string) =>
    invoke<void>("set_host_read_mode", { url, mode }),
  clearHostReadMode: (url: string) => invoke<void>("clear_host_read_mode", { url }),
  openWebViewReader: (url: string, mangaId: number | null, labels: ReaderWebViewLabels) =>
    invoke<WebViewReaderOutcome>("open_webview_reader", { url, mangaId, labels }),
  recordWebViewReaderProgress: (
    mangaId: number,
    url: string,
    title: string,
    scrollRatio?: number,
    migratedOriginHost?: string
  ) =>
    invoke<void>("record_webview_reader_progress", {
      mangaId,
      url,
      title,
      scrollRatio: scrollRatio ?? 0,
      migratedOriginHost: migratedOriginHost ?? null,
    }),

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

  discoverMangaUrlsStream: (
    query: string,
    nonCanvasOnly = false,
    onEvent?: (ev: UrlDiscoveryStreamEvent) => void
  ) => {
    const channel = new Channel<UrlDiscoveryStreamEvent>();
    if (onEvent) {
      channel.onmessage = onEvent;
    }
    return invoke<UrlDiscoveryResponse>("discover_manga_urls_stream", {
      query,
      nonCanvasOnly,
      onEvent: channel,
    });
  },
  cancelMangaUrlDiscovery: () => invoke<void>("cancel_manga_url_discovery"),

  translateMangaPage: (
    mangaId: number,
    chapterUrl: string,
    pageToken: string,
    forceRefresh = false
  ) =>
    invoke<PageRenderJson>("translate_manga_page", {
      mangaId,
      chapterUrl,
      pageToken,
      forceRefresh,
    }),
  translateMangaPagesBatch: (
    mangaId: number,
    chapterUrl: string,
    pageTokens: string[],
    forceRefresh = false
  ) =>
    invoke<PageRenderJson[]>("translate_manga_pages_batch", {
      mangaId,
      chapterUrl,
      pageTokens,
      forceRefresh,
    }),
  cancelAiTranslationJobs: (chapterUrl?: string | null) =>
    invoke<void>("cancel_ai_translation_jobs", { chapterUrl: chapterUrl ?? null }),
  translateWebViewSnapshot: (mangaId: number, chapterUrl: string, imagePath: string) =>
    invoke<PageRenderJson>("translate_webview_snapshot", {
      mangaId,
      chapterUrl,
      imagePath,
    }),
  cancelWebViewSnapshotTranslate: () => invoke<void>("cancel_webview_snapshot_translate"),
  updateReaderWebViewOverlay: (
    sessionId: string,
    seq: number,
    renderJson: string | null,
    statusText: string,
    errorText: string | null
  ) =>
    invoke<void>("update_reader_webview_overlay", {
      sessionId,
      seq,
      renderJson,
      statusText,
      errorText,
    }),
  resumeReaderWebView: (sessionId: string, retranslateNow = false) =>
    invoke<void>("resume_reader_webview", { sessionId, retranslateNow }),
  bakeTranslatedPageImage: (
    pageToken: string,
    renderJson: PageRenderJson,
    mangaTitle?: string | null,
    pageIndex?: number | null
  ) =>
    invoke<SavedImageOutcome>("bake_translated_page_image", {
      pageToken,
      renderJson,
      mangaTitle: mangaTitle ?? null,
      pageIndex: pageIndex ?? null,
    }),
  getAiTranslationCapabilities: () =>
    invoke<AiCapabilitiesView>("get_ai_translation_capabilities"),
  manageLocalNmtModel: (action: LocalModelAction, packId?: string | null) =>
    invoke<LocalNmtModelsStatus>("manage_local_nmt_model", {
      action,
      packId: packId ?? null,
    }),
  manageLocalOcrModel: (action: LocalModelAction, packId?: string | null) =>
    invoke<LocalOcrModelsStatus>("manage_local_ocr_model", {
      action,
      packId: packId ?? null,
    }),
  manageLocalNerModel: (action: LocalModelAction) =>
    invoke<LocalNerModelStatus>("manage_local_ner_model", { action }),
  manageLocalSlmModel: (action: LocalSlmAction, endpointOrPath?: string | null) =>
    invoke<LocalSlmStatus>("manage_local_slm_model", {
      action,
      endpointOrPath: endpointOrPath ?? null,
    }),
  fetchAiProviderModels: (provider: TranslationEngineKind, apiKey?: string | null) =>
    invoke<ProviderModelsResult>("fetch_ai_provider_models", {
      provider,
      apiKey: apiKey ?? null,
    }),
  manageAiMangaGlossary: (
    action: GlossaryAction,
    mangaId: number,
    termSrc?: string | null,
    termDst?: string | null,
    aliases?: string[] | null,
    reading?: string | null,
    entityType?: EntityType | null,
    locked?: boolean | null
  ) =>
    invoke<GlossaryEntry[]>("manage_ai_manga_glossary", {
      action,
      mangaId,
      termSrc: termSrc ?? null,
      termDst: termDst ?? null,
      aliases: aliases ?? null,
      reading: reading ?? null,
      entityType: entityType ?? null,
      locked: locked ?? null,
    }),
  setMangaTranslationPrefs: (
    mangaId: number,
    sourceLang: string,
    targetLang: string | null,
    readingDirection: ReadingDirection
  ) =>
    invoke<MangaTranslationPrefsView>("set_manga_translation_prefs", {
      mangaId,
      sourceLang,
      targetLang,
      readingDirection,
    }),
  clearAiTranslationCache: () => invoke<number>("clear_ai_translation_cache"),
  notifyNetworkChanged: (params?: {
    isVpnActive?: boolean;
    systemProxyHost?: string | null;
    systemProxyPort?: number | null;
  }) =>
    invoke<void>("notify_network_changed", {
      isVpnActive: params?.isVpnActive ?? null,
      systemProxyHost: params?.systemProxyHost ?? null,
      systemProxyPort: params?.systemProxyPort ?? null,
    }),

  getEngineTuneState: (
    url: string,
    kind: EngineTuneKind,
    isCanvas = false,
    mangaId?: number | null
  ) =>
    invoke<EngineTuneStateView>("get_engine_tune_state", {
      url,
      kind,
      isCanvas,
      mangaId: mangaId ?? null,
    }),
  saveMangaPinnedEngine: (params: {
    url: string;
    kind: EngineTuneKind;
    mangaId: number;
    isCanvas?: boolean;
    stoppedEngine?: StoppedEngineKind | null;
  }) =>
    invoke<EngineTuneStateView>("save_manga_pinned_engine", {
      url: params.url,
      kind: params.kind,
      mangaId: params.mangaId,
      isCanvas: params.isCanvas ?? false,
      stoppedEngine: params.stoppedEngine ?? null,
    }),
  previewEngineLevelChange: (params: {
    url: string;
    kind: EngineTuneKind;
    targetLevel: number;
    isCanvas?: boolean;
    stoppedEngine?: StoppedEngineKind | null;
    mangaId?: number | null;
    afterCaptcha?: boolean;
  }) =>
    invoke<EngineLevelPreviewView>("preview_engine_level_change", {
      url: params.url,
      kind: params.kind,
      targetLevel: params.targetLevel,
      isCanvas: params.isCanvas ?? false,
      stoppedEngine: params.stoppedEngine ?? null,
      mangaId: params.mangaId ?? null,
      afterCaptcha: params.afterCaptcha ?? false,
    }),
  confirmEngineLevelChange: (params: {
    url: string;
    kind: EngineTuneKind;
    confirmedLevel: number;
    isCanvas?: boolean;
    stoppedEngine?: StoppedEngineKind | null;
    mangaId?: number | null;
    chapterUrl?: string | null;
  }) =>
    invoke<EngineTuneStateView>("confirm_engine_level_change", {
      url: params.url,
      kind: params.kind,
      confirmedLevel: params.confirmedLevel,
      isCanvas: params.isCanvas ?? false,
      stoppedEngine: params.stoppedEngine ?? null,
      mangaId: params.mangaId ?? null,
      chapterUrl: params.chapterUrl ?? null,
    }),
  undoEngineLevelChange: (params: {
    url: string;
    kind: EngineTuneKind;
    isCanvas?: boolean;
    mangaId?: number | null;
    chapterUrl?: string | null;
  }) =>
    invoke<EngineTuneStateView>("undo_engine_level_change", {
      url: params.url,
      kind: params.kind,
      isCanvas: params.isCanvas ?? false,
      mangaId: params.mangaId ?? null,
      chapterUrl: params.chapterUrl ?? null,
    }),
  openReportWrongPicker: (params: {
    url: string;
    kind: EngineTuneKind;
    targetKey: string;
    labels: PickerLabelsPayload;
  }) =>
    invoke<PickerSessionView>("open_report_wrong_picker", {
      url: params.url,
      kind: params.kind,
      targetKey: params.targetKey,
      labels: params.labels,
    }),
  runReportWrongFilterSearch: (params: {
    url: string;
    kind: EngineTuneKind;
    samples: PickedElementSample[];
    stoppedEngine?: StoppedEngineKind | null;
    crossCheckUrl?: string | null;
    afterCaptcha?: boolean;
  }) =>
    invoke<ReportWrongRunView>("run_report_wrong_filter_search", {
      url: params.url,
      kind: params.kind,
      samples: params.samples,
      stoppedEngine: params.stoppedEngine ?? null,
      crossCheckUrl: params.crossCheckUrl ?? null,
      afterCaptcha: params.afterCaptcha ?? false,
    }),
  confirmReportWrongRule: (params: {
    url: string;
    kind: EngineTuneKind;
    filterRule: SavedFilterRule;
    isCanvas?: boolean;
    stoppedEngine?: StoppedEngineKind | null;
    mangaId?: number | null;
    chapterUrl?: string | null;
  }) =>
    invoke<EngineTuneStateView>("confirm_report_wrong_rule", {
      url: params.url,
      kind: params.kind,
      filterRule: params.filterRule,
      isCanvas: params.isCanvas ?? false,
      stoppedEngine: params.stoppedEngine ?? null,
      mangaId: params.mangaId ?? null,
      chapterUrl: params.chapterUrl ?? null,
    }),
  restorePreviousEngineRule: (params: {
    url: string;
    kind: EngineTuneKind;
    mangaId?: number | null;
    chapterUrl?: string | null;
  }) =>
    invoke<EngineTuneStateView>("restore_previous_engine_rule", {
      url: params.url,
      kind: params.kind,
      mangaId: params.mangaId ?? null,
      chapterUrl: params.chapterUrl ?? null,
    }),
  forceStopEngineTune: (reason?: string) =>
    invoke<void>("force_stop_engine_tune", { reason: reason ?? "user_force_stop" }),
  setEngineTuneCaptchaPaused: (mode: "paused" | "running") =>
    invoke<void>("set_engine_tune_captcha_paused", { mode }),
  setChapterCanvasHtmlOnly: (mangaId: number, chapterUrl: string) =>
    invoke<void>("set_chapter_canvas_html_only", { mangaId, chapterUrl }),
  consumeEngineTuneRecoveryNotice: () =>
    invoke<boolean>("consume_engine_tune_recovery_notice"),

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
  onExtractionJobProgress: (cb: (job: ExtractionJobSummary) => void): Promise<UnlistenFn> =>
    listen<ExtractionJobSummary>("extraction-job-progress", (e) => cb(e.payload)),
  onExtractionJobDone: (cb: (job: ExtractionJobSummary) => void): Promise<UnlistenFn> =>
    listen<ExtractionJobSummary>("extraction-job-done", (e) => cb(e.payload)),
  onExtractionJobFailed: (cb: (job: ExtractionJobSummary) => void): Promise<UnlistenFn> =>
    listen<ExtractionJobSummary>("extraction-job-failed", (e) => cb(e.payload)),
  onLibraryCoverUpdated: (
    cb: (ev: { mangaId: number; coverToken: string | null; pending?: boolean }) => void
  ): Promise<UnlistenFn> =>
    listen<{ mangaId: number; coverToken: string | null; pending?: boolean }>(
      "library://covers-updated",
      (e) => cb(e.payload)
    ),
};
