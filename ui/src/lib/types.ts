export type Language = "en" | "vi" | "zh" | "ja" | "ru" | "ko" | "th";

export type Theme = "system" | "light" | "dark";

export type NavDestination = "home" | "sources" | "bookmarks" | "history" | "settings";

export type BackgroundMediaKind = "none" | "image" | "video";

export interface CustomBackgroundSettings {
  kind: BackgroundMediaKind;
  fileName: string | null;
  mimeType: string | null;
  revision: number;
  lightBlurPx: number;
  darkBlurPx: number;
  videoMuted: boolean;
}

export interface PickedBackgroundPreview {
  cancelled: boolean;
  stagingName: string | null;
  mediaKind: BackgroundMediaKind;
  mimeType: string | null;
  width: number;
  height: number;
  fps: number | null;
  sizeBytes: number;
  needsWarning: boolean;
}

export interface UiCustomizationSettings {
  navOrder: NavDestination[];
  background: CustomBackgroundSettings;
}

export type ImageWidth =
  | { mode: "fit_window" }
  | { mode: "percent"; value: number }
  | { mode: "px"; value: number };

export type ReaderBg = "dark" | "light" | "follow_theme";

export type OrientationLockMode = "auto" | "portrait" | "landscape";

export type FloatingEdge = "left" | "right";

export type FloatingScreenKey =
  | "home"
  | "sources"
  | "browse"
  | "bookmarks"
  | "history"
  | "manga"
  | "reader"
  | "settings";

export interface FloatingButtonPosition {
  edge: FloatingEdge;
  verticalPercent: number;
}

export interface FloatingButtonsSettings {
  scrollToTopScreens: FloatingScreenKey[];
  scrollToTop: FloatingButtonPosition;
  showReaderSettings: boolean;
  readerSettings: FloatingButtonPosition;
  showOrientationLock: boolean;
  orientationLock: FloatingButtonPosition;
  autoDimInReader: boolean;
}

export interface DeviceSettings {
  customName: string | null;
}

export type DoubleTapAction = "zoom" | "toggle_toolbar" | "next_page" | "disabled";

export type OneHandedMode = "default" | "left" | "right";

export type BatterySaverMode = "off" | "fps60" | "fps30";

export type BackgroundNetworkPolicy = "any" | "wifi_only";

export type CompletedCheckPolicy = "skip" | "include";

export interface AccessibilitySettings {
  oneHandedMode: OneHandedMode;
  reduceMotion: boolean;
  batterySaver: BatterySaverMode;
  autoBatterySaver: boolean;
}

export type SettingsSection =
  | "appearance"
  | "device"
  | "reader"
  | "floating"
  | "accessibility"
  | "network"
  | "updates"
  | "sources"
  | "cache";

export type HideAction = "hide" | "unhide";

export interface VerticalModeSettings {
  pageGapPx: number;
  dimUnfocused: boolean;
  dimLevel: number;
  noGapMode: boolean;
}

export interface ReaderBehaviorSettings {
  keepScreenOn: boolean;
  skipBrokenImages: boolean;
  autoMarkReadOnOpen: boolean;
  doubleTapAction: DoubleTapAction;
  verticalMarginPx: number;
  navigationSpeed: number;
}

export interface ReaderSettings {
  width: ImageWidth;
  gapPx: number;
  preloadImages: number;
  autoNextChapter: boolean;
  autoWebtoonDetect: boolean;
  orientationLock: OrientationLockMode;
  readerBg: ReaderBg;
  vertical: VerticalModeSettings;
  behavior: ReaderBehaviorSettings;
}

export type NetworkServiceType = "encrypted_dns" | "dns_filtering" | "local_tunnel";

export interface DohProfileInfo {
  id: string;
  label: string;
  description: string;
  endpointUrl: string;
  serviceType: NetworkServiceType;
}

export interface NetworkProviderInfo {
  id: string;
  name: string;
  serviceType: NetworkServiceType;
  summary: string;
  limitations: string;
  requiresAccountId: boolean;
  accountIdLabel: string | null;
  profiles: DohProfileInfo[];
}

export interface DohConfig {
  enabled: boolean;
  providerId: string;
  profileId: string;
  customProfileId: string | null;
  allowSystemFallback: boolean;
}

export interface DohTestResult {
  ok: boolean;
  latencyMs: number;
  providerName: string;
  profileLabel: string;
  resolvedIps: number;
  error: string | null;
}

export type ProxyProtocol = "http" | "https" | "socks5";

export interface ProxyEndpoint {
  protocol: ProxyProtocol;
  host: string;
  port: number;
  username: string | null;
  password: string | null;
}

export type DomainRuleAction = "use_default" | "force_proxy" | "force_direct" | "custom_proxy";

export interface DomainProxyRule {
  domain: string;
  action: DomainRuleAction;
  customProxy: ProxyEndpoint | null;
}

export interface ProxyConfig {
  enabled: boolean;
  defaultProxy: ProxyEndpoint;
  allowDirectFallback: boolean;
  domainRules: DomainProxyRule[];
}

export interface ProxyTestResult {
  ok: boolean;
  latencyMs: number;
  statusCode: number | null;
  targetUrl: string;
  viaProxy: string;
  error: string | null;
}

export interface UpdateSettings {
  enabled: boolean;
  intervalHours: number;
  notifyWindows: boolean;
  checkAppUpdates: boolean;
  backgroundNetwork: BackgroundNetworkPolicy;
  completedPolicy: CompletedCheckPolicy;
  lastPromptedAppVersion: string | null;
}

export interface BackgroundPermissionsStatus {
  notificationsGranted: boolean;
  notificationsCanRequest: boolean;
  ignoringBatteryOptimizations: boolean;
  powerSaveMode: boolean;
}

export interface UpdateErrorSummaryEntry {
  mangaId: number;
  title: string;
  errorCode: string;
  domain: string;
}

export interface SourceSettings {
  headlessEnabled: boolean;
  maxConnPerHost: number;
  speedLimitKbps: number;
}

export interface CacheSettings {
  maxMb: number;
}

export type TranslationEngineKind =
  | "google_translate"
  | "local_nmt"
  | "local_slm"
  | "gemini"
  | "groq"
  | "openrouter";

export type ReadingDirection = "auto" | "rtl" | "ltr";
export type TranslationStyle = "natural" | "literal" | "casual";
export type HonorificsMode = "keep" | "adapt";
export type SfxMode = "skip" | "translate";
export type OverlayMode = "replace" | "peek_bilingual" | "original";
export type TranslateTriggerMode = "manual_page" | "auto_chapter";
export type ModelDownloadNetwork = "wifi_only" | "any_network";
export type LocalNmtPackId = "mlkit_fast" | "qwen3_06b" | "hymt3_18b";
export type LocalNmtDownloadPhase = "idle" | "downloading" | "verifying" | "error";

export interface UrlDiscoverySettings {
  customSearchEndpoint: string | null;
  customSearchApiKey: string | null;
  defaultNonCanvasOnly: boolean;
}

export interface AiTranslationSettings {
  engine: TranslationEngineKind;
  sourceLang: string;
  targetLang: string;
  readingDirection: ReadingDirection;
  translationStyle: TranslationStyle;
  honorificsMode: HonorificsMode;
  useChapterContext: boolean;
  sfxMode: SfxMode;
  overlayMode: OverlayMode;
  fontScalePercent: number;
  maskOpacityPercent: number;
  triggerMode: TranslateTriggerMode;
  autoFallbackToGoogle: boolean;
  modelDownloadNetwork: ModelDownloadNetwork;
  localNmtModel: LocalNmtPackId;
  localSlmEndpoint: string | null;
  localSlmModelPath: string | null;
  geminiModel: string;
  geminiApiKey: string | null;
  groqModel: string;
  groqApiKey: string | null;
  openrouterModel: string;
  openrouterApiKey: string | null;
  debugApiBaseOverride: string | null;
}

export type ReadingNotificationPrivacyMode = "auto" | "always" | "off";

export interface ReadingNotificationSettings {
  enabled: boolean;
  privacyMode: ReadingNotificationPrivacyMode;
}

export interface ReadingNotificationLabels {
  channelName: string;
  channelDescription: string;
  chapterPrefix: string;
  pageLabel: string;
  continueAction: string;
  nextChapterAction: string;
  openPopupAction: string;
  privacyPlaceholderTitle: string;
  privacyPlaceholderSubtitle: string;
}

export interface ReadingProgressNotificationInput {
  mangaId: number;
  mangaTitle: string;
  coverToken: string | null;
  ageRating: string | null;
  tags: string[];
  genres: string[];
  chapterUrl: string;
  chapterName: string;
  chapterNumber: number | null;
  chapterIndex: number | null;
  totalChapters: number | null;
  pageIndex: number;
  totalPages: number;
  progressRatio: number;
  nextChapterUrl: string | null;
  isActiveReading: boolean;
  labels: ReadingNotificationLabels;
}

export interface ReadingNotificationShowResult {
  shown: boolean;
  popupActionIncluded: boolean;
  strategy: string;
}

export type ReadingNotificationActionKind = "continue" | "next_chapter";

export interface ReadingNotificationDeepLink {
  nonce: string;
  mangaId: number;
  chapterUrl: string;
  pageIndex: number;
  scrollRatio: number;
  actionKind: ReadingNotificationActionKind;
  openedInPopup: boolean;
}

export interface Settings {
  language: Language;
  theme: Theme;
  ui: UiCustomizationSettings;
  device: DeviceSettings;
  reader: ReaderSettings;
  floating: FloatingButtonsSettings;
  accessibility: AccessibilitySettings;
  readingNotification: ReadingNotificationSettings;
  updates: UpdateSettings;
  sources: SourceSettings;
  doh: DohConfig;
  proxy: ProxyConfig;
  cache: CacheSettings;
  urlDiscovery: UrlDiscoverySettings;
  aiTranslation: AiTranslationSettings;
}

export interface DeviceInsets {
  cutoutTop: number;
  cutoutBottom: number;
  cutoutLeft: number;
  cutoutRight: number;
  gestureLeft: number;
  gestureRight: number;
  imeBottom: number;
}

export interface DeviceEnvInfo {
  platform: "android" | string;
  sdkInt: number;
  manufacturer: string;
  model: string;
  skin: string;
  realDeviceName: string;
  orientation: "portrait" | "landscape" | string;
  orientationLock: OrientationLockMode | string;
  viewportWidthDp: number;
  viewportHeightDp: number;
  immersive: boolean;
  insets: DeviceInsets;
}

export interface NotificationPermissionInfo {
  granted: boolean;
  canRequest: boolean;
}

export interface OrientationLockReply {
  ok: boolean;
  mode: string;
}

export type UrlKind =
  | "WEBSITE_HOME"
  | "CATALOG_PAGE"
  | "SEARCH_PAGE"
  | "MANGA_DETAIL"
  | "CHAPTER_PAGE"
  | "IMAGE_URL"
  | "API_ENDPOINT"
  | "REDIRECTED_URL"
  | "LOGIN_PAGE"
  | "VERIFICATION_PAGE"
  | "PAYWALL_PAGE"
  | "NOT_A_COMIC_PAGE"
  | "UNSUPPORTED_URL"
  | "INVALID_URL"
  | "BLOCKED_OR_RESTRICTED";

export type SourceErrorCode =
  | "INVALID_URL"
  | "UNSUPPORTED_WEBSITE"
  | "NOT_A_COMIC_PAGE"
  | "SOURCE_DETECTION_FAILED"
  | "CHAPTER_NOT_FOUND"
  | "CHAPTER_CONTENT_NOT_LOADED"
  | "JAVASCRIPT_RENDER_REQUIRED"
  | "BROWSER_ENGINE_UNAVAILABLE"
  | "LOGIN_REQUIRED"
  | "SESSION_EXPIRED"
  | "VERIFICATION_REQUIRED"
  | "ACCESS_DENIED"
  | "GEO_RESTRICTION"
  | "PAYWALL_OR_SUBSCRIPTION_REQUIRED"
  | "DRM_PROTECTED_CONTENT"
  | "EXTRACTION_NOT_PERMITTED"
  | "UNSUPPORTED_API_FORMAT"
  | "UNSUPPORTED_IMAGE_FORMAT"
  | "IMAGE_DECODE_FAILED"
  | "IMAGE_REQUEST_FAILED"
  | "IMAGE_SOURCE_CHANGED"
  | "RATE_LIMITED"
  | "NETWORK_TIMEOUT"
  | "DNS_RESOLUTION_FAILED"
  | "TLS_CONNECTION_FAILED"
  | "SERVER_ERROR"
  | "ADAPTER_OUTDATED"
  | "ADAPTER_EXECUTION_FAILED"
  | "REQUEST_CANCELLED"
  | "UNKNOWN_SOURCE_ERROR";

export type FailureCategoryGroup =
  | "source_detection"
  | "chapter_identification"
  | "content_loading"
  | "image_extraction"
  | "access_permission"
  | "unsupported_format"
  | "network";

export type ExtractionStrategyKind =
  | "site_adapter"
  | "structured_data_and_api"
  | "native_html"
  | "browser_rendering"
  | "authenticated_browser";

export type RecoveryActionKind =
  | "retry"
  | "open_browser_reading_mode"
  | "sign_in_via_browser"
  | "complete_verification"
  | "open_original_website"
  | "configure_network_or_proxy"
  | "export_diagnostics";

export interface StrategyAttemptTrace {
  strategy: ExtractionStrategyKind;
  adapterId: string | null;
  outcome: string;
  candidatesFound: number;
  validatedCount: number;
  durationMs: number;
}

export interface SourceDiagnosticReport {
  reportId?: string | null;
  reasonCode?: string | null;
  errorCode: SourceErrorCode | null;
  failureGroup: FailureCategoryGroup | null;
  titleVi: string | null;
  explanationVi: string | null;
  titleEn: string | null;
  explanationEn: string | null;
  retryable: boolean;
  userInteractionRequired: boolean;
  browserReadingAvailable: boolean;
  suggestedActionVi: string | null;
  suggestedActionEn: string | null;
  recoveryActions: RecoveryActionKind[];
  timestampUnix: number;
}

export type ChapterLoadPriority = "primary" | "prefetch";

export interface FormattedAppError {
  title: string;
  detail: string;
  blockedUrl?: string;
  externalUrl?: string;
  reportId?: string;
  reasonCode?: string;
  code?: SourceErrorCode;
  failureGroup?: FailureCategoryGroup;
  suggestedAction?: string;
  retryable?: boolean;
  userInteractionRequired?: boolean;
  browserReadingAvailable?: boolean;
  report?: SourceDiagnosticReport;
}

export type RecognitionStatus =
  | "WEBSITE_IDENTIFIED"
  | "PAGE_TYPE_IDENTIFIED"
  | "MANGA_IDENTIFIED"
  | "CATALOG_IDENTIFIED"
  | "SEARCH_RESULTS_EXTRACTED"
  | "CHAPTER_IDENTIFIED"
  | "IMAGE_RESOURCES_EXTRACTED"
  | "WEBSITE_SUPPORTED_BUT_PAGE_UNRECOGNIZED"
  | "UNSUPPORTED_WEBSITE"
  | "INVALID_URL"
  | "NETWORK_FAILURE"
  | "DNS_FAILURE"
  | "TLS_FAILURE"
  | "API_FAILURE"
  | "RATE_LIMITED"
  | "HTTP_ERROR"
  | "PARSING_FAILURE"
  | "MISSING_METADATA"
  | "IMAGE_EXTRACTION_FAILURE"
  | "ACCESS_RESTRICTED"
  | "VERIFICATION_REQUIRED"
  | "CONTENT_PROTECTED";

export interface RecognitionDiagnostic {
  status: RecognitionStatus;
  urlKind: UrlKind;
  website: string | null;
  adapter: string | null;
  submittedUrl: string;
  resolvedUrl: string | null;
  stage: string;
  httpStatus: number | null;
  detail: string;
  suggestedAction: string | null;
  confidence?: number;
  report?: SourceDiagnosticReport | null;
  timestampUnix: number;
}

export type ChapterAccessState = "free" | "wait_free" | "locked";
export type ChapterDownloadStatus = "pending" | "downloading" | "done" | "failed";
export type MangaDownloadStatus = "none" | "downloading" | "done" | "partial" | "failed" | "cancelled";

export interface MangaDownloadProgressEvent {
  mangaId: number;
  status: MangaDownloadStatus;
  completedChapters: number;
  failedChapters: number;
  totalChapters: number;
  currentChapterIndex: number | null;
  currentChapterNumber: string | null;
  currentChapterStatus: ChapterDownloadStatus | null;
  imagesDone: number;
  imagesTotal: number;
  error: string | null;
}

export interface ImportMangaResult {
  manga: MangaView;
  startChapterUrl: string | null;
  metadataMissing?: boolean;
}

export interface PrivateDnsInfo {
  mode: string | null;
  specifier: string | null;
  hasActiveNetwork: boolean | null;
}

export interface ChallengeSessionReply {
  verified: boolean;
  cancelled: boolean;
  timedOut: boolean;
  host: string;
  userAgent: string;
  finalUrl: string;
  expiresInSecs: number;
  webviewError: string | null;
}

export type HostLoginStatus =
  | "completed"
  | "cancelled"
  | "timed_out"
  | "google_blocked"
  | "network_error"
  | "webview_error";

export interface HostLoginOutcome {
  status: HostLoginStatus;
  domain: string;
  hasCredentials: boolean;
  stillOnLoginPage: boolean;
  errorDetail: string | null;
}

export interface LoginWebViewLabels {
  close: string;
  done: string;
  httpsOnlyNotice: string;
  googleBlockedNotice: string;
  offlineNotice: string;
}

export interface HostAuthSessionSummary {
  domain: string;
  updatedAt: number;
}

export interface ReaderWebViewLabels {
  close: string;
  bookmark: string;
  bookmarked: string;
  tryNormal: string;
  translate?: string;
  translating?: string;
  translateOn?: string;
  noText?: string;
}

export interface WebViewReaderOutcome {
  action: string;
  mangaId: number;
  finalUrl: string;
  finalTitle: string;
  bookmarked: boolean;
  error: string | null;
}

export interface ChapterRefView {
  url: string;
  name: string;
  number: number | null;
  idx: number;
  read: boolean;
  volume: string | null;
  publishedAt: string | null;
  language: string | null;
  sourceId: string | null;
  accessState: ChapterAccessState;
  scanlationGroup: string | null;
  waitFreeAt: string | null;
  downloadStatus: ChapterDownloadStatus;
  pageCount: number;
  downloadError: string | null;
}

export interface ProgressView {
  chapterUrl: string;
  chapterName: string;
  scrollRatio: number;
  pageIndex: number;
  readAt: number;
}

export type ReaderModeOverride = "vertical_strip" | "vertical_grouped" | null;

export interface ExternalRating {
  source: string;
  score: number | null;
  url: string | null;
}

export interface MangaView {
  id: number;
  url: string;
  site: string;
  title: string;
  coverToken: string | null;
  coverPending?: boolean;
  hasNew: boolean;
  bookmarked: boolean;
  hidden: boolean;
  unreadCount: number;
  isCompleted: boolean;
  readerModeOverride: ReaderModeOverride;
  readerSettings: ReaderSettings | null;
  detectedWebtoon: boolean;
  detectedLayout?: "manga" | "webtoon" | null;
  latestChapterName: string | null;
  sourceId: string | null;
  canonicalUrl: string | null;
  altTitles: string[];
  originalTitle: string | null;
  authors: string[];
  artists: string[];
  description: string | null;
  genres: string[];
  tags: string[];
  status: string | null;
  language: string | null;
  downloadStatus: MangaDownloadStatus;
  metadataMissing?: boolean;
  externalRatings: ExternalRating[];
  availableLanguages: string[];
  ageRating: string | null;
  scanlationGroup: string | null;
  chapters: ChapterRefView[];
  progress: ProgressView | null;
}

export interface HiddenMangaView {
  id: number;
  url: string;
  site: string;
  title: string;
  coverToken: string | null;
  latestChapterName: string | null;
}

export interface FilterTagOption {
  id: string;
  label: string;
  url: string | null;
}

export interface FilterOptionItem {
  value: string;
  label: string;
}

export type FilterAxisKind = "single_select" | "multi_select";

export interface FilterAxis {
  key: string;
  label: string;
  kind: FilterAxisKind;
  options: FilterOptionItem[];
}

export interface SiteFilterSchema {
  tags: FilterTagOption[];
  extraAxes: FilterAxis[];
  filterEndpoint: string | null;
  includeTagParam: string | null;
  excludeTagParam: string | null;
  commaJoinedTags: boolean;
  minChaptersParam: string | null;
  keywordParam: string | null;
}

export type UpdatedWithinFilter = "any" | "last_24h" | "last_7d" | "last_30d" | "last_365d";

export interface CatalogFilterQuery {
  query?: string | null;
  includeTags: string[];
  excludeTags: string[];
  minChapters?: number | null;
  updatedWithin?: UpdatedWithinFilter;
  extra: Record<string, string>;
}

export interface CatalogEntryView {
  url: string;
  title: string;
  altTitles: string[];
  coverToken: string | null;
  latestChapter: string | null;
  status: string | null;
  genres: string[];
  sourceId: string | null;
  chapterCount: number | null;
  updatedAt: string | null;
}

export interface NavLinkView {
  label: string;
  url: string;
  kind: UrlKind;
}

export interface PaginationView {
  currentPage: number;
  totalPages: number | null;
  prevUrl: string | null;
  nextUrl: string | null;
  pageUrlTemplate?: string | null;
}

export interface CatalogPageView {
  url: string;
  site: string;
  siteName: string;
  title: string;
  urlKind: UrlKind;
  query: string | null;
  searchUrlTemplate?: string | null;
  entries: CatalogEntryView[];
  categories: NavLinkView[];
  pagination: PaginationView;
  filterSchema: SiteFilterSchema;
  sourceId: number | null;
}

export interface ResolveResponse {
  kind: "manga" | "chapter" | "catalog" | string;
  manga: MangaView | null;
  startAt: ChapterRefView | null;
  catalog: CatalogPageView | null;
  diagnostic: RecognitionDiagnostic;
}

export interface ChapterView {
  url: string;
  name: string;
  images: string[];
  prev: string | null;
  next: string | null;
  prevFree: string | null;
  nextFree: string | null;
  mangaId: number | null;
  accessState: ChapterAccessState;
  waitFreeAt: string | null;
  scanlationGroup: string | null;
  lockReason: string | null;
}

export type ChapterLoadEvent =
  | { event: "started"; url: string }
  | {
      event: "pageReady";
      pageIndex: number;
      totalPagesHint: number | null;
      imageToken: string;
    }
  | { event: "completed"; chapter: ChapterView; partial: boolean }
  | { event: "failed"; message: string };

export interface HistoryItemView {
  mangaId: number;
  mangaUrl: string;
  site: string;
  title: string;
  coverToken: string | null;
  coverPending?: boolean;
  chapterUrl: string;
  chapterName: string;
  scrollRatio: number;
  pageIndex: number;
  readAt: number;
  addedAt: number;
  latestChapterUrl: string | null;
  latestChapterName: string | null;
  hasNew: boolean;
  bookmarked: boolean;
  totalChapters: number;
  unreadCount: number;
  isCompleted: boolean;
  currentChapterIdx: number | null;
}

export type VisibilityFilter = "main_only" | "supplemental_only" | "all";
export type SourcePlacement = "auto" | "force_main" | "force_supplemental";
export type VisibilityPatch = "unchanged" | "move_to_main" | "move_to_supplemental";

export interface SavedSourceView {
  id: number;
  sourceKey: string;
  displayName: string;
  baseUrl: string;
  sourceKind: string;
  parserRef: string | null;
  searchTemplate: string | null;
  iconToken: string | null;
  isEnabled: boolean;
  isSupplemental: boolean;
  manualVisibility: boolean;
  createdAt: number;
  updatedAt: number;
  filterSchema: SiteFilterSchema;
}

export interface SourceSearchGroupView {
  source: SavedSourceView;
  entries: CatalogEntryView[];
  error: string | null;
}

export interface MultiSourceSearchResponse {
  query: string;
  groups: SourceSearchGroupView[];
}

export type SourceSearchStreamEvent =
  | { event: "started"; query: string; total: number }
  | { event: "group"; group: SourceSearchGroupView; done: number; total: number }
  | { event: "finished"; query: string; total: number };

export interface LocalMangaLookup {
  manga: MangaView;
  isStale: boolean;
}

export type FeedbackReportKind = "bug" | "suggestion";

export interface FeedbackReportRequest {
  kind: FeedbackReportKind;
  title: string;
  description: string;
  attachLogs: boolean;
  logIds: number[];
}

export interface FormattedFeedbackReport {
  markdown: string;
  githubIssueUrl: string;
  urlTruncated: boolean;
  includedLogs: number;
}

export type LibrarySortField = "added" | "title";
export type SortDirection = "desc" | "asc";

export type BookmarkSort = "newest" | "title" | "recent_read" | "has_new";

export interface BookmarkItemView {
  mangaId: number;
  mangaUrl: string;
  site: string;
  title: string;
  coverToken: string | null;
  coverPending?: boolean;
  bookmarkedAt: number;
  latestChapterUrl: string | null;
  latestChapterName: string | null;
  hasNew: boolean;
  totalChapters: number;
  unreadCount: number;
  isCompleted: boolean;
  chapterUrl: string | null;
  chapterName: string | null;
  scrollRatio: number | null;
  pageIndex: number | null;
  readAt: number | null;
  currentChapterIdx: number | null;
  readerModeOverride: ReaderModeOverride;
  detectedWebtoon: boolean;
}

export interface NotificationItemView {
  id: number;
  mangaId: number;
  mangaTitle: string;
  coverToken: string | null;
  chapterRange: string;
  latestChapterUrl: string;
  chapterCount: number;
  read: boolean;
  createdAt: number;
  kind?: string;
  chapterKey?: string | null;
  chapterName?: string | null;
  status?: string;
  errorCode?: string | null;
  canOpenWebview?: boolean;
  priority?: number;
  detailJson?: string | null;
}

export type ExtractionJobKind = "explicit" | "prefetch";

export type ExtractionJobState =
  | "queued"
  | "running"
  | "paused"
  | "ready"
  | "webview_only"
  | "failed"
  | "interrupted"
  | "cancelled";

export interface ExtractionJobSummary {
  jobId: string;
  chapterKey: string;
  mangaId: number;
  mangaTitle: string;
  chapterName: string;
  kind: ExtractionJobKind;
  state: ExtractionJobState;
  isCanvas: boolean;
  pagesSaved: number;
  pagesTotal: number | null;
  notifyOnDone: boolean;
  errorCode: string | null;
  statusHint: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface ChapterReadyCheckView {
  available: boolean;
  chapterUrl: string;
  chapterName: string;
  scrollRatio: number;
  pageIndex: number;
}

export interface LastReadingDestination {
  mangaId: number;
  chapterUrl: string;
  chapterName: string;
  scrollRatio: number;
  pageIndex: number;
  readAt: number;
}

export interface StorageOverviewView {
  totalBytes: number;
  mangaCount: number;
  sourceCount: number;
}

export interface StorageMangaItemView {
  mangaId: number;
  title: string;
  site: string;
  coverToken: string | null;
  bytes: number;
  bookmarked: boolean;
  inHistory: boolean;
  hidden: boolean;
}

export interface StorageSourceItemView {
  id: number;
  displayName: string;
  baseUrl: string;
  iconToken: string | null;
  mangaCount: number;
  isSupplemental: boolean;
}

export interface CacheInfo {
  bytes: number;
  files: number;
}

export interface CacheSourceStats {
  site: string;
  bytes: number;
  files: number;
}

export interface CacheMangaStats {
  mangaId: number;
  title: string;
  site: string;
  bytes: number;
  files: number;
}

export interface CrashRecoverySession {
  mangaId: number;
  mangaTitle: string;
  chapterUrl: string;
  chapterName: string;
  scrollRatio: number;
  pageIndex: number;
  readingMode: string;
  updatedAt: number;
}

export interface DiagnosticLogEntry {
  id: number;
  createdAt: number;
  level: "crash" | "error" | "warn" | "info" | string;
  category: string;
  message: string;
  detail: string | null;
  source: string | null;
  chapterUrl: string | null;
  stackTrace: string | null;
  failedUrl: string | null;
  resolvedUrl: string | null;
  httpStatus: number | null;
  adapter: string | null;
  parsingStage: string | null;
  apiError: string | null;
}

export interface NewDiagnosticLog {
  level: string;
  category: string;
  message: string;
  detail?: string | null;
  source?: string | null;
  chapterUrl?: string | null;
  stackTrace?: string | null;
  failedUrl?: string | null;
  resolvedUrl?: string | null;
  httpStatus?: number | null;
  adapter?: string | null;
  parsingStage?: string | null;
  apiError?: string | null;
}

export interface SavedDiagnosticFile {
  path: string;
  bytes: number;
  logCount: number;
}

export interface FoundUpdate {
  mangaId: number;
  title: string;
  latest: string;
}

export interface UpdateProgress {
  done: number;
  total: number;
}

export interface UpdateSummary {
  checked: number;
  found: FoundUpdate[];
  cancelled?: boolean;
}

export interface AppReleaseInfo {
  currentVersion: string;
  latestVersion: string;
  tagName: string;
  releaseUrl: string;
  downloadUrl: string | null;
  downloadSize: number | null;
  downloadSha256: string | null;
  publishedAt: string | null;
  updateAvailable: boolean;
  canAutoInstall: boolean;
}

export type UpdateStage = "downloading" | "verifying" | "backing_up" | "installing";

export interface UpdateDownloadProgress {
  stage: UpdateStage;
  downloadedBytes: number;
  totalBytes: number | null;
}

export type InstallStatus =
  | "installer_launched"
  | "permission_required"
  | "opened_browser";

export interface InstallUpdateOutcome {
  status: InstallStatus;
}

export type AppError =
  | { kind: "invalid_url"; message: string }
  | { kind: "unsupported_source"; host: string; message: string }
  | { kind: "timeout"; timeout_secs: number; message: string }
  | { kind: "dns_failure"; host: string; message: string }
  | { kind: "tls_failure"; host: string; message: string }
  | { kind: "rate_limited"; retry_after_secs: number | null; message: string }
  | { kind: "access_restricted"; host: string; status: number; message: string }
  | { kind: "api_failure"; service: string; status: number | null; message: string }
  | { kind: "http_error"; status: number; message: string }
  | { kind: "network"; message: string }
  | { kind: "blocked"; host: string; url: string }
  | { kind: "content_protected"; host: string; url: string; message: string }
  | { kind: "not_recognized"; message: string }
  | { kind: "missing_metadata"; message: string }
  | { kind: "missing_images"; message: string }
  | { kind: "invalid_image_format"; message: string }
  | { kind: "corrupted_data"; message: string }
  | { kind: "encrypted_archive"; message: string }
  | { kind: "unsupported_format"; message: string }
  | { kind: "not_found"; message: string }
  | { kind: "db"; message: string }
  | {
      kind: "source_failure";
      code: SourceErrorCode;
      message: string;
      report: SourceDiagnosticReport;
    }
  | { kind: "cancelled"; code?: string; message?: string }
  | { kind: "internal"; message: string };

export type TachibkMatchKind = "none" | "local_library" | "web_library" | "catalog_entry";

export interface TachibkCategoryPreview {
  name: string;
  order: number;
  mangaCount: number;
}

export interface TachibkMangaPreview {
  index: number;
  title: string;
  author: string | null;
  artist: string | null;
  description: string | null;
  genres: string[];
  categories: string[];
  status: string | null;
  coverToken: string | null;
  sourceName: string | null;
  favorite: boolean;
  totalChapters: number;
  readChapters: number;
  bookmarkedChapters: number;
  lastReadAt: number | null;
  dateAdded: number | null;
  trackingCount: number;
  matchedMangaId: number | null;
  matchedMangaTitle: string | null;
  matchKind: TachibkMatchKind;
}

export interface TachibkBackupPreview {
  sourcePath: string | null;
  uploadId: string | null;
  fileName: string;
  fileSize: number;
  totalManga: number;
  matchedLocalCount: number;
  matchedExistingCount: number;
  unmatchedCount: number;
  totalChapters: number;
  totalReadChapters: number;
  categories: TachibkCategoryPreview[];
  entries: TachibkMangaPreview[];
}

export interface TachibkImportRequest {
  sourcePath: string | null;
  uploadId: string | null;
  selectedIndices: number[];
  syncReadingProgress: boolean;
  importMetadataOnly: boolean;
  importCategories: boolean;
  importBookmarks: boolean;
}

export interface TachibkImportReport {
  linkedLocalCount: number;
  updatedExistingCount: number;
  createdCatalogCount: number;
  skippedCount: number;
  syncedChaptersRead: number;
  syncedBookmarks: number;
  syncedHistory: number;
  importedMangaIds: number[];
}

export interface BackupBlockSelection {
  manga: boolean;
  trackers: boolean;
  prefs: boolean;
}

export type BackupImportMode = "smart_merge" | "overwrite";

export interface BackupProgressEvent {
  stage: string;
  percent: number;
  current: number;
  total: number;
  detail: string;
}

export interface BackupExportResult {
  saved: boolean;
  cancelled: boolean;
  fileName: string;
  displayPath: string | null;
  fileSizeBytes: number;
  compressedBytes: number;
  uncompressedBytes: number;
  mangaCount: number;
  trackerCount: number;
  includedPrefs: boolean;
  timestampMs: number;
}

export interface BackupPreviewView {
  filePath: string;
  fileName: string;
  fileSizeBytes: number;
  compressedBytes: number;
  uncompressedBytes: number;
  formatVersion: number;
  timestampMs: number;
  appVersion: string;
  deviceName: string;
  checksumHex: string;
  mangaCount: number;
  interactedChapterCount: number;
  trackerCount: number;
  sourceCount: number;
  categoryCount: number;
  hasManga: boolean;
  hasTrackers: boolean;
  hasPrefs: boolean;
  isTempFile: boolean;
}

export interface BackupImportReport {
  mode: BackupImportMode;
  addedManga: number;
  mergedManga: number;
  mergedChapters: number;
  restoredBookmarks: number;
  restoredTrackers: number;
  restoredPrefs: boolean;
}

export interface SavedImageOutcome {
  savedPath: string;
  fileName: string;
  bytes: number;
}

export interface SetCoverOutcome {
  mangaId: number;
  coverToken: string;
}

export type DetectedLayout = "webtoon" | "manga" | "manual_override" | "undecided";
export type DetectionSignal = "override" | "metadata" | "dimensions" | "none";

export interface LayoutDetectionResult {
  layout: DetectedLayout;
  signal: DetectionSignal;
  decided: boolean;
  isWebtoon: boolean;
  medianRatio: number;
  sampledPages: number;
}

export type ExtensionFormatKind =
  | "proto_binary_index"
  | "nested_sources_json"
  | "flat_source_json"
  | "catalog_object_json"
  | "meta_repo_json"
  | "single_text_manifest";

export type ExtensionRefreshMode = "cached" | "refresh";

export interface ExtractedExtensionSourceView {
  baseUrl: string;
  displayName: string;
  host: string;
  lang: string;
  isNsfw: boolean;
  iconUrl: string | null;
  alreadySaved: boolean;
}

export interface ExtensionHistoryItemView {
  id: number;
  label: string;
  inputUrl: string;
  resolvedIndexUrl: string;
  formatKind: ExtensionFormatKind;
  sourceCount: number;
  lastFetchedAt: number;
  createdAt: number;
}

export interface ExtensionUrlPreview {
  historyId: number;
  label: string;
  inputUrl: string;
  resolvedIndexUrl: string;
  formatKind: ExtensionFormatKind;
  lastFetchedAt: number;
  fromCache: boolean;
  sources: ExtractedExtensionSourceView[];
}

export type SourceBarSubmitOutcome =
  | { kind: "savedSource"; source: SavedSourceView }
  | { kind: "extensionPreview"; preview: ExtensionUrlPreview };

export interface SelectedExtensionSourceInput {
  baseUrl: string;
  displayName: string;
  isNsfw: boolean;
  iconUrl: string | null;
}

export interface ImportExtensionSourcesResult {
  addedCount: number;
  skippedCount: number;
  sources: SavedSourceView[];
}

export type CanvasStatus = "non_canvas" | "unknown" | "canvas_likely" | "canvas_confirmed";
export type ProbeState = "queued" | "verified" | "failed";

export interface UrlSuggestionView {
  url: string;
  canonicalUrl: string;
  title: string;
  host: string;
  sourceName: string;
  coverToken: string | null;
  chapterCount: number;
  effectiveChapters: number;
  chapterCountEstimated: boolean;
  latestChapterLabel: string | null;
  canvasStatus: CanvasStatus;
  titleScore: number;
  probeState: ProbeState;
  probeLatencyMs: number;
  alreadyInLibrary: boolean;
  libraryMangaId: number | null;
}

export interface UrlDiscoveryResponse {
  query: string;
  expandedTitles: string[];
  items: UrlSuggestionView[];
}

export type UrlDiscoveryStreamEvent =
  | { event: "started"; query: string; expandedTitles: string[]; totalSources: number }
  | { event: "upsert"; items: UrlSuggestionView[]; doneSources: number; totalSources: number }
  | { event: "finished"; totalItems: number; verifiedItems: number };

export type TextAlign = "center" | "left";

export interface NormRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface MaskRect {
  x: number;
  y: number;
  w: number;
  h: number;
  rx: number;
  fill: string;
  feather: number;
}

export interface TranslatedBubbleLayer {
  id: number;
  mask: MaskRect;
  textBox: NormRect;
  lines: string[];
  fontPx: number;
  lineHeight: number;
  align: TextAlign;
  color: string;
  stroke: string;
  strokePx: number;
  original: string;
  translated: string;
  missingGlossaryTerms?: string[];
}

export interface GlossaryMissingWarning {
  bubbleId: number;
  source: string;
  expectedTarget: string;
}

export interface PageRenderJson {
  v: number;
  pageHash: string;
  engine: string;
  srcLang: string;
  targetLang: string;
  w: number;
  h: number;
  partial: boolean;
  fallbackUsed: boolean;
  layers: TranslatedBubbleLayer[];
  glossaryWarnings?: GlossaryMissingWarning[];
}

export interface AiCapabilitiesView {
  gmsAvailable: boolean;
  downloadedNmtPacks: string[];
  downloadingNmtPackId: string | null;
  nmtDownloadPhase: LocalNmtDownloadPhase;
  nmtDownloadProgress: number;
  nmtDownloadedBytes: number;
  nmtTotalBytes: number;
  nmtDownloadError: string | null;
  deviceTotalRamMb: number;
  availableStorageMb: number;
  downloadedOcrPacks: string[];
  activeOcrEngine: string;
  nerModelReady: boolean;
  localSlmReady: boolean;
  localSlmPath: string | null;
  localSlmEndpoint: string | null;
}

export interface LocalNerModelStatus {
  ready: boolean;
}

export interface LocalNmtModelsStatus {
  downloadedPacks: string[];
  downloadingPackId: string | null;
  phase: LocalNmtDownloadPhase;
  progressPercent: number;
  downloadedBytes: number;
  totalBytes: number;
  error: string | null;
  deviceTotalRamMb: number;
  availableStorageMb: number;
}

export interface LocalOcrModelsStatus {
  downloadedPacks: string[];
  activeOcrEngine: string;
}

export interface LocalSlmStatus {
  ready: boolean;
  endpoint: string | null;
  modelPath: string | null;
  detail: string;
}

export interface ProviderModelPreset {
  id: string;
  label: string;
  badge: string;
}

export interface ProviderModelInfo {
  id: string;
  label: string;
  recommended: boolean;
}

export interface ProviderModelsResult {
  provider: TranslationEngineKind;
  presets: ProviderModelPreset[];
  liveModels: ProviderModelInfo[];
  keyValid: boolean;
}

export type EntityType = "character" | "place" | "structure" | "organization" | "other";

export interface GlossaryTerm {
  termSrc: string;
  termDst: string;
}

export interface GlossaryEntry {
  seriesId: string;
  source: string;
  aliases: string[];
  reading: string | null;
  target: string | null;
  type: EntityType;
  locked: boolean;
  userEdited: boolean;
}

export interface MangaTranslationPrefsView {
  mangaId: number;
  sourceLang: string;
  targetLang: string | null;
  readingDirection: ReadingDirection;
}

export type LocalModelAction = "list" | "download" | "cancel" | "delete";
export type LocalSlmAction = "status" | "set_endpoint" | "delete";
export type GlossaryAction = "list" | "upsert" | "delete" | "set_locked";

export type EngineTuneKind = "manga" | "source" | "chapter";

export type StoppedEngineKind =
  | "manga_static_html"
  | "manga_raw_regex"
  | "manga_linked_resource"
  | "manga_webview_dom"
  | "source_catalog_api"
  | "source_cms_html"
  | "source_generic_html"
  | "source_embedded_json"
  | "source_webview_dom"
  | "chapter_static_html"
  | "chapter_webview_dom";

export interface PickedElementSample {
  targetKey: string;
  selector: string;
  generalSelector: string;
  ancestorSelectors: string[];
  tagName: string;
  href: string | null;
  imageUrl: string | null;
  textPreview: string;
  width: number;
  height: number;
  domPath: string;
  elementId: string | null;
  classTokens: string[];
}

export interface SavedFilterRule {
  filterName: string;
  selectors: Record<string, string>;
  excludeSelectors: string[];
  minImageEdge: number | null;
  allowOutsideMain: boolean;
}

export interface PreviewImageItem {
  url: string;
  label: string | null;
  change: "added" | "removed";
}

export interface PreviewTextItem {
  fieldKey: string;
  before: string;
  after: string;
}

export interface EnginePreviewDiff {
  imageChanges: PreviewImageItem[];
  visibleImages: PreviewImageItem[];
  overflowCount: number;
  addedCount: number;
  removedCount: number;
  textChanges: PreviewTextItem[];
  hasChanges: boolean;
}

export interface EngineTuneStateView {
  domain: string;
  kind: EngineTuneKind;
  stoppedEngine: StoppedEngineKind;
  pinnedEngine: StoppedEngineKind | null;
  activeLevel: number;
  undoLevel: number | null;
  canUndo: boolean;
  hasActiveFilter: boolean;
  hasPreviousFilter: boolean;
  recoveryStatus: string | null;
}

export interface EngineLevelPreviewView {
  taskId: number;
  status: string;
  stoppedEngine: StoppedEngineKind;
  currentLevel: number;
  proposedLevel: number;
  diff: EnginePreviewDiff;
  captchaUrl: string | null;
  suggestWebview: boolean;
  errorReason: string | null;
}

export interface ReportWrongRunView {
  taskId: number;
  status: string;
  stoppedEngine: StoppedEngineKind;
  matched: boolean;
  triedFilters: number;
  winningRule: SavedFilterRule | null;
  diff: EnginePreviewDiff;
  crossCheckPassed: boolean | null;
  crossCheckUrl: string | null;
  crossCheckCount: number | null;
  captchaUrl: string | null;
  suggestWebview: boolean;
  errorReason: string | null;
}

export interface PickerLabelsPayload {
  targetLabel: string;
  requiredCount: number;
  browseLabel: string;
  selectLabel: string;
  confirmTitle: string;
  confirmOkLabel: string;
  confirmCancelLabel: string;
  doneLabel: string;
  cancelLabel: string;
}

export interface PickerSessionView {
  cancelled: boolean;
  samples: PickedElementSample[];
  finalUrl: string;
  captchaDetected: boolean;
  webviewCrashed: boolean;
  error: string | null;
}
