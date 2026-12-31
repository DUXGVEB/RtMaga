import {
  V5_EXTRA_LOCALES,
  V6_EXTRA_LOCALES,
  V7_EXTRA_LOCALES,
  V9_EXTRA_LOCALES,
  V10_EXTRA_LOCALES,
} from "./i18nV5ToV10Locales";
import type { Language } from "./types";

export const LANGUAGE_OPTIONS: { code: Language; label: string; locale: string }[] = [
  { code: "en", label: "English", locale: "en-US" },
  { code: "vi", label: "Tiếng Việt", locale: "vi-VN" },
  { code: "zh", label: "中文", locale: "zh-CN" },
  { code: "ja", label: "日本語", locale: "ja-JP" },
  { code: "ru", label: "Русский", locale: "ru-RU" },
  { code: "ko", label: "한국어", locale: "ko-KR" },
  { code: "th", label: "ไทย", locale: "th-TH" },
];

export interface Dictionary {
  brandSubtitle: string;
  navHome: string;
  navHistory: string;
  navSettings: string;
  checkUpdates: string;
  checking: string;
  checkingProgress: (done: number, total: number) => string;
  checkUpdatesTooltip: string;
  lightMode: string;
  darkMode: string;

  newChapters: string;
  continueReading: string;
  viewAllHistory: string;
  noRecentTitle: string;

  linkPlaceholder: string;
  publicSourceHint: string;
  fetching: string;
  open: string;
  openVerification: string;
  waitingVerification: string;
  toastOpeningVerify: string;
  toastVerifyDone: string;

  badgeNew: string;
  chaptersBtn: string;
  backHome: string;
  refreshChapters: string;
  refreshing: string;
  toastChaptersUpdated: string;
  chapterCount: (n: number) => string;
  continueChapter: (name: string) => string;
  startReading: string;
  readFromFirst: string;
  chaptersHeading: string;
  filterChapters: string;
  newestFirst: string;
  oldestFirst: string;

  back: string;
  backTooltip: string;
  readingFallback: string;
  prevChapterTooltip: string;
  nextChapterTooltip: string;
  quickSettingsTooltip: string;
  fullscreenTooltip: string;
  imageWidth: string;
  fitWindow: string;
  autoAppendNext: string;
  readerBg: string;
  bgDark: string;
  bgLight: string;
  bgAppTheme: string;
  loadingPages: string;
  retry: string;
  loadingNextChapter: string;
  nextChapter: string;
  reachedLatest: string;
  failedPage: (n: number) => string;
  pageAlt: (n: number) => string;

  historyTitle: string;
  historySubtitle: string;
  clearAll: string;
  confirmClear: string;
  cancel: string;
  historyEmptyTitle: string;
  historyEmptyDesc: string;
  today: string;
  yesterday: string;
  earlier: string;
  removeHistoryTooltip: string;
  toastRemovedHistory: string;
  toastClearedHistory: string;

  settingsTitle: string;
  settingsSubtitle: string;
  appearanceSection: string;
  languageLabel: string;
  languageDesc: string;
  colorThemeLabel: string;
  colorThemeDesc: string;
  themeSystem: string;
  themeLight: string;
  themeDark: string;
  readerSection: string;
  widthModeLabel: string;
  widthModeDesc: string;
  widthPixels: string;
  widthPercent: string;
  widthLabelPx: (px: number) => string;
  widthLabelPct: (pct: number) => string;
  gapLabel: (px: number) => string;
  gapDesc: string;
  preloadLabel: (n: number) => string;
  preloadDesc: string;
  autoAppendDesc: string;
  updatesSection: string;
  checkNow: string;
  autoCheckLabel: string;
  autoCheckDesc: string;
  checkIntervalLabel: string;
  everyHours: (h: number) => string;
  notificationsLabel: string;
  notificationsDesc: string;
  sourcesSection: string;
  headlessLabel: string;
  headlessDesc: string;
  cacheSection: string;
  cacheUsageLabel: string;
  cacheUsageDesc: (size: string, files: number) => string;
  calculating: string;
  clearCache: string;
  clearing: string;
  maxCacheLabel: (mb: number) => string;
  toastCacheCleared: string;
  toastCacheClearFailed: string;
  toastSettingsSaveFailed: string;
  dismissNotification: string;

  toastFoundOne: (title: string, latest: string) => string;
  toastFoundMany: (n: number) => string;
  toastNoHistoryToCheck: string;
  toastNoNewChapters: (checked: number) => string;
  toastCheckFailed: string;

  appUpdatesSection: string;
  aboutLicenseLabel: string;
  aboutCopyright: string;
  aboutNoWarranty: string;
  aboutViewLicense: string;
  aboutLicenseOpenFailed: string;
  appVersionLabel: (v: string) => string;
  checkAppUpdatesLabel: string;
  checkAppUpdatesDesc: string;
  checkReleaseNow: string;
  releaseAvailableBanner: (version: string) => string;
  downloadUpdate: string;
  viewRelease: string;
  dismissUpdate: string;
  releaseUpToDate: (version: string) => string;
  releaseCheckFailed: string;
  releaseOpenFailed: string;
  updatePromptQuestion: string;
  updateDataSafeNote: string;
  updateDownloadAndInstall: string;
  updateInstallNow: string;
  updateLater: string;
  updateStageDownloading: string;
  updateStageVerifying: string;
  updateStageBackingUp: string;
  updateStageInstalling: string;
  updateStatusRestarting: string;
  updateAndroidPermissionHint: string;
  updateAndroidInstallerOpened: string;
  toastHistoryUpdateFailed: string;

  errInvalidUrlTitle: string;
  errInvalidUrlDetail: string;
  errBlockedTitle: (host: string) => string;
  errBlockedDetail: string;
  errNotRecognizedTitle: string;
  errNotRecognizedDetail: string;
  errNetworkTitle: string;
  errNotFoundTitle: string;
  errAppTitle: string;
  errGenericTitle: string;

  modeVertical: string;
  verticalStyleLabel: string;
  verticalStyleDesc: string;
  verticalContinuous: string;
  verticalGrouped: string;
  snapModeLabel: string;
  snapNone: string;
  snapPage: string;
  snapGroup: string;
  groupSnapLabel: string;
  groupAlignLabel: string;
  alignCenter: string;
  alignStart: string;
  dimUnfocusedLabel: string;
  dimUnfocusedDesc: string;
  dimLevelLabel: (pct: number) => string;

  proxySection: string;
  proxySubtitle: string;
  proxyDirect: string;
  proxyEnabled: string;
  proxyProtocolLabel: string;
  proxyHostLabel: string;
  proxyPortLabel: string;
  proxyUsernameLabel: string;
  proxyPasswordLabel: string;
  proxyFailClosedLabel: string;
  proxyFailClosedDesc: string;
  proxyTestUrlLabel: string;
  proxyTestBtn: string;
  proxyTesting: string;
  proxyTestOk: (ms: number, status: number | null) => string;
  proxyTestFailed: (msg: string) => string;
  proxyDomainRulesTitle: string;
  proxyDomainRulesDesc: string;
  proxyDomainPlaceholder: string;
  proxyRuleForceProxy: string;
  proxyRuleForceDirect: string;
  proxyRuleCustomProxy: string;
  proxyAddRule: string;
  proxyRemoveRule: string;
  proxyNoRules: string;

}

const en: Dictionary = {
  brandSubtitle: "Clean Manga Reader",
  navHome: "Home",
  navHistory: "History",
  navSettings: "Settings",
  checkUpdates: "Check for updates",
  checking: "Checking...",
  checkingProgress: (d, t) => `Checking (${d}/${t})`,
  checkUpdatesTooltip: "Check for new chapters across manga in history",
  lightMode: "Light mode",
  darkMode: "Dark mode",

  newChapters: "New Chapters",
  continueReading: "Continue Reading",
  viewAllHistory: "View all history",
  noRecentTitle: "No recent manga yet",

  linkPlaceholder: "Paste manga/chapter URL or search by title...",
  publicSourceHint: "Paste a public comic or chapter link. RtMaga detects page images and loads them automatically. Chapters requiring sign-in or payment are skipped.",
  fetching: "Fetching",
  open: "Open",
  openVerification: "Open verification window",
  waitingVerification: "Waiting for verification...",
  toastOpeningVerify: "Opening browser window for manual verification...",
  toastVerifyDone: "Verification complete. Retrying manga fetch...",

  badgeNew: "New",
  chaptersBtn: "Chapters",
  backHome: "Home",
  refreshChapters: "Refresh chapters",
  refreshing: "Refreshing...",
  toastChaptersUpdated: "Chapter list updated.",
  chapterCount: (n) => (n === 1 ? "1 chapter" : `${n} chapters`),
  continueChapter: (name) => `Continue · ${name}`,
  startReading: "Start reading",
  readFromFirst: "Read from Chapter 1",
  chaptersHeading: "Chapters",
  filterChapters: "Filter chapters...",
  newestFirst: "Newest",
  oldestFirst: "Oldest",

  back: "Back",
  backTooltip: "Back (Esc)",
  readingFallback: "Reading",
  prevChapterTooltip: "Previous chapter (Left Arrow)",
  nextChapterTooltip: "Next chapter (Right Arrow)",
  quickSettingsTooltip: "Quick reader settings",
  fullscreenTooltip: "Toggle fullscreen (F)",
  imageWidth: "Image width",
  fitWindow: "Fit window",
  autoAppendNext: "Auto-append next chapter",
  readerBg: "Reader background",
  bgDark: "Dark",
  bgLight: "Light",
  bgAppTheme: "App theme",
  loadingPages: "Loading chapter pages...",
  retry: "Retry",
  loadingNextChapter: "Loading next chapter...",
  nextChapter: "Next Chapter",
  reachedLatest: "You have reached the latest chapter",
  failedPage: (n) => `Failed to load page ${n}`,
  pageAlt: (n) => `Page ${n}`,

  historyTitle: "Reading History",
  historySubtitle:
    "New chapters are checked automatically for manga listed here. Removing an entry stops update checks.",
  clearAll: "Clear all",
  confirmClear: "Confirm clear",
  cancel: "Cancel",
  historyEmptyTitle: "History is empty",
  historyEmptyDesc: "Manga will appear here as soon as you open your first chapter.",
  today: "Today",
  yesterday: "Yesterday",
  earlier: "Earlier",
  removeHistoryTooltip: "Remove from history",
  toastRemovedHistory: "Removed from history and stopped checking for updates.",
  toastClearedHistory: "Reading history cleared.",

  settingsTitle: "Settings",
  settingsSubtitle: "All changes are saved automatically and take effect immediately.",
  appearanceSection: "Appearance",
  languageLabel: "Language",
  languageDesc: "Choose the display language for menus, settings, and notifications.",
  colorThemeLabel: "Color theme",
  colorThemeDesc: "Choose light, dark, or follow your OS preference.",
  themeSystem: "System",
  themeLight: "Light",
  themeDark: "Dark",
  readerSection: "Reader",
  widthModeLabel: "Image width mode",
  widthModeDesc: "Set a fixed pixel width, viewport percentage, or fit to window.",
  widthPixels: "Pixels",
  widthPercent: "Percent",
  widthLabelPx: (px) => `Width (${px} px)`,
  widthLabelPct: (pct) => `Width (${pct}%)`,
  gapLabel: (px) => `Gap between pages (${px} px)`,
  gapDesc: "Set to 0 px for seamless vertical strips.",
  preloadLabel: (n) => `Preload ahead (${n} images)`,
  preloadDesc: "Prefetch upcoming pages below the viewport for smoother scrolling.",
  autoAppendDesc: "Disable to show a Next Chapter button at the end instead.",
  updatesSection: "Chapter Updates",
  checkNow: "Check now",
  autoCheckLabel: "Auto-check history & bookmarks",
  autoCheckDesc: "Runs in the background at your selected interval.",
  checkIntervalLabel: "Check interval",
  everyHours: (h) => (h === 1 ? "Every 1 hour" : `Every ${h} hours`),
  notificationsLabel: "Notifications",
  notificationsDesc: "Show an Android notification when new chapters are found.",
  sourcesSection: "Sources",
  headlessLabel: "Background WebView mode",
  headlessDesc: "Automatically used via Android WebView when a site loads page images with JavaScript.",
  cacheSection: "Image Cache",
  cacheUsageLabel: "Current disk usage",
  cacheUsageDesc: (size, files) => `${size} (${files} cached images)`,
  calculating: "Calculating...",
  clearCache: "Clear cache",
  clearing: "Clearing...",
  maxCacheLabel: (mb) => `Max cache size (${mb} MB)`,
  toastCacheCleared: "Image cache cleared.",
  toastCacheClearFailed: "Failed to clear image cache.",
  toastSettingsSaveFailed: "Failed to save settings.",
  dismissNotification: "Dismiss notification",

  toastFoundOne: (title, latest) => `New chapter: ${title} (${latest})`,
  toastFoundMany: (n) => `${n} manga have new chapters`,
  toastNoHistoryToCheck: "No manga in history to check yet.",
  toastNoNewChapters: (c) => `Checked ${c} manga — no new chapters yet.`,
  toastCheckFailed: "Failed to check for updates right now.",

  appUpdatesSection: "Application Updates",
  aboutLicenseLabel: "License",
  aboutCopyright: "Copyright (c) 2025-2026 RtMaga (DUXGVEB).",
  aboutNoWarranty: "Provided with no warranty of any kind, express or implied.",
  aboutViewLicense: "View LICENSE",
  aboutLicenseOpenFailed: "Could not open the license page.",
  appVersionLabel: (v) => `Current version: v${v}`,
  checkAppUpdatesLabel: "Check for new releases on startup",
  checkAppUpdatesDesc: "Automatically detect when a newer version of RtMaga is available.",
  checkReleaseNow: "Check for release",
  releaseAvailableBanner: (v) => `RtMaga v${v} is available`,
  downloadUpdate: "Download",
  viewRelease: "View release",
  dismissUpdate: "Dismiss",
  releaseUpToDate: (v) => `You are on the latest version (v${v}).`,
  releaseCheckFailed: "Could not check for new releases right now.",
  releaseOpenFailed: "Could not open the release link.",
  updatePromptQuestion:
    "Would you like RtMaga to download and install this update automatically now?",
  updateDataSafeNote:
    "Your reading history, progress, library, and settings are automatically backed up and preserved.",
  updateDownloadAndInstall: "Download & Install",
  updateInstallNow: "Install now",
  updateLater: "Later",
  updateStageDownloading: "Downloading update...",
  updateStageVerifying: "Verifying integrity...",
  updateStageBackingUp: "Backing up history & settings...",
  updateStageInstalling: "Launching installer...",
  updateStatusRestarting: "Installer started. RtMaga will close and relaunch automatically.",
  updateAndroidPermissionHint:
    "Please enable 'Install unknown apps' for RtMaga in the opened Settings screen, then return and tap 'Install now' (file is already downloaded).",
  updateAndroidInstallerOpened:
    "System installer opened. Confirm installation to upgrade without losing your data.",
  toastHistoryUpdateFailed: "Could not update reading history.",

  errInvalidUrlTitle: "Invalid URL",
  errInvalidUrlDetail: "Please paste a valid manga or chapter link (starting with https://...).",
  errBlockedTitle: (host) => `${host} requires verification`,
  errBlockedDetail:
    "This site enabled anti-bot protection. Open a browser window to complete verification, then try again.",
  errNotRecognizedTitle: "Could not recognize manga content",
  errNotRecognizedDetail:
    "Try pasting a direct manga overview or chapter link, or enable Background browser mode in Settings.",
  errNetworkTitle: "Could not connect to the website",
  errNotFoundTitle: "Not found",
  errAppTitle: "Application error",
  errGenericTitle: "Something went wrong",

  modeVertical: "Vertical",
  verticalStyleLabel: "Vertical layout",
  verticalStyleDesc: "Choose seamless continuous scrolling or grouped pages per view.",
  verticalContinuous: "Continuous strip",
  verticalGrouped: "Grouped pages",
  snapModeLabel: "Snap behavior",
  snapNone: "Free",
  snapPage: "Page",
  snapGroup: "Group",
  groupSnapLabel: "Snap to group",
  groupAlignLabel: "Group alignment",
  alignCenter: "Center",
  alignStart: "Top / Start",
  dimUnfocusedLabel: "Dim unfocused pages",
  dimUnfocusedDesc: "Softly dim pages or groups outside your current focus area.",
  dimLevelLabel: (pct) => `Dim intensity (${pct}%)`,

  proxySection: "Network Proxy (Region Bypass)",
  proxySubtitle:
    "In-app proxy only — does not alter system VPN settings or route other applications.",
  proxyDirect: "Direct",
  proxyEnabled: "Proxy",
  proxyProtocolLabel: "Protocol",
  proxyHostLabel: "Proxy host",
  proxyPortLabel: "Port",
  proxyUsernameLabel: "Username (optional)",
  proxyPasswordLabel: "Password (optional)",
  proxyFailClosedLabel: "Allow direct connection on proxy error",
  proxyFailClosedDesc:
    "Off by default (recommended) to prevent accidental real-IP exposure if the proxy fails.",
  proxyTestUrlLabel: "Test URL",
  proxyTestBtn: "Test connection",
  proxyTesting: "Testing...",
  proxyTestOk: (ms, status) =>
    status ? `Connected via proxy (${ms} ms, HTTP ${status})` : `Connected via proxy (${ms} ms)`,
  proxyTestFailed: (msg) => `Proxy test failed: ${msg}`,
  proxyDomainRulesTitle: "Per-source routing rules",
  proxyDomainRulesDesc: "Override proxy routing for specific manga site domains.",
  proxyDomainPlaceholder: "Domain (e.g. example.com)",
  proxyRuleForceProxy: "Force Proxy",
  proxyRuleForceDirect: "Force Direct",
  proxyRuleCustomProxy: "Custom Proxy",
  proxyAddRule: "Add rule",
  proxyRemoveRule: "Remove",
  proxyNoRules: "No per-source overrides configured.",

};

const vi: Dictionary = {
  brandSubtitle: "Đọc truyện gọn nhẹ",
  navHome: "Trang chủ",
  navHistory: "Lịch sử",
  navSettings: "Cài đặt",
  checkUpdates: "Kiểm tra chương mới",
  checking: "Đang kiểm tra...",
  checkingProgress: (d, t) => `Đang kiểm tra (${d}/${t})`,
  checkUpdatesTooltip: "Kiểm tra chương mới cho các truyện trong lịch sử",
  lightMode: "Chế độ sáng",
  darkMode: "Chế độ tối",

  newChapters: "Có chương mới",
  continueReading: "Đọc tiếp",
  viewAllHistory: "Xem tất cả lịch sử",
  noRecentTitle: "Chưa có truyện nào gần đây",

  linkPlaceholder: "Dán liên kết truyện/chương hoặc nhập tên để tìm...",
  publicSourceHint: "Dán liên kết truyện hoặc chương công khai. RtMaga tự tìm và tải ảnh khi đọc; chương yêu cầu đăng nhập hoặc thanh toán sẽ bị bỏ qua.",
  fetching: "Đang tải",
  open: "Mở truyện",
  openVerification: "Mở cửa sổ để tự xác minh",
  waitingVerification: "Đang chờ xác minh...",
  toastOpeningVerify: "Đang mở cửa sổ trình duyệt để bạn tự xác minh...",
  toastVerifyDone: "Đã xác minh xong, đang thử tải lại truyện...",

  badgeNew: "Chương mới",
  chaptersBtn: "Chương",
  backHome: "Trang chủ",
  refreshChapters: "Làm mới chương",
  refreshing: "Đang làm mới...",
  toastChaptersUpdated: "Đã cập nhật danh sách chương mới nhất.",
  chapterCount: (n) => `${n} chương`,
  continueChapter: (name) => `Đọc tiếp · ${name}`,
  startReading: "Đọc từ đầu",
  readFromFirst: "Đọc từ chương đầu",
  chaptersHeading: "Danh sách chương",
  filterChapters: "Tìm số chương...",
  newestFirst: "Mới nhất",
  oldestFirst: "Cũ nhất",

  back: "Quay lại",
  backTooltip: "Quay lại (Esc)",
  readingFallback: "Đang đọc",
  prevChapterTooltip: "Chương trước (←)",
  nextChapterTooltip: "Chương sau (→)",
  quickSettingsTooltip: "Tùy chỉnh nhanh",
  fullscreenTooltip: "Toàn màn hình (F)",
  imageWidth: "Độ rộng ảnh",
  fitWindow: "Vừa khung",
  autoAppendNext: "Tự động nối chương tiếp theo",
  readerBg: "Nền trình đọc",
  bgDark: "Tối",
  bgLight: "Sáng",
  bgAppTheme: "Theo ứng dụng",
  loadingPages: "Đang tải ảnh chương...",
  retry: "Thử lại",
  loadingNextChapter: "Đang nối chương tiếp theo...",
  nextChapter: "Chương tiếp theo",
  reachedLatest: "Bạn đã đọc đến chương mới nhất",
  failedPage: (n) => `Không tải được trang ${n}`,
  pageAlt: (n) => `Trang ${n}`,

  historyTitle: "Lịch sử đọc",
  historySubtitle:
    "Ứng dụng tự động kiểm tra chương mới cho các truyện có mặt tại đây. Xóa khỏi lịch sử sẽ ngừng kiểm tra.",
  clearAll: "Xóa tất cả",
  confirmClear: "Xác nhận xóa tất cả",
  cancel: "Hủy",
  historyEmptyTitle: "Lịch sử trống",
  historyEmptyDesc: "Truyện sẽ xuất hiện tại đây ngay khi bạn mở đọc chương đầu tiên.",
  today: "Hôm nay",
  yesterday: "Hôm qua",
  earlier: "Cũ hơn",
  removeHistoryTooltip: "Xóa khỏi lịch sử",
  toastRemovedHistory: "Đã xóa khỏi lịch sử và ngừng kiểm tra chương mới.",
  toastClearedHistory: "Đã xóa toàn bộ lịch sử đọc.",

  settingsTitle: "Cài đặt",
  settingsSubtitle: "Mọi thay đổi được lưu tự động và áp dụng ngay.",
  appearanceSection: "Giao diện",
  languageLabel: "Ngôn ngữ",
  languageDesc: "Chọn ngôn ngữ hiển thị cho giao diện, cài đặt và thông báo.",
  colorThemeLabel: "Chủ đề màu",
  colorThemeDesc: "Chọn giao diện sáng, tối hoặc tự động theo hệ thống.",
  themeSystem: "Hệ thống",
  themeLight: "Sáng",
  themeDark: "Tối",
  readerSection: "Trình đọc truyện",
  widthModeLabel: "Chế độ độ rộng ảnh",
  widthModeDesc: "Giữ cố định theo điểm ảnh, theo phần trăm hoặc vừa cửa sổ.",
  widthPixels: "Điểm ảnh",
  widthPercent: "Phần trăm",
  widthLabelPx: (px) => `Độ rộng (${px} px)`,
  widthLabelPct: (pct) => `Độ rộng (${pct}%)`,
  gapLabel: (px) => `Khoảng cách giữa các ảnh (${px} px)`,
  gapDesc: "Đặt 0 px để ảnh nối liền mạch theo chiều dọc.",
  preloadLabel: (n) => `Số ảnh tải trước (${n} ảnh)`,
  preloadDesc: "Tải sẵn ảnh phía dưới để cuộn mượt hơn.",
  autoAppendDesc: "Tắt tùy chọn này nếu bạn muốn hiện nút chuyển chương ở cuối trang.",
  updatesSection: "Cập nhật chương mới",
  checkNow: "Kiểm tra ngay",
  autoCheckLabel: "Tự động kiểm tra Lịch sử & Đánh dấu",
  autoCheckDesc: "Chạy nền theo chu kỳ đã chọn.",
  checkIntervalLabel: "Chu kỳ kiểm tra",
  everyHours: (h) => `Mỗi ${h} giờ`,
  notificationsLabel: "Gửi thông báo hệ thống",
  notificationsDesc: "Hiện thông báo khi phát hiện chương mới.",
  sourcesSection: "Nguồn dữ liệu",
  headlessLabel: "Trình duyệt chạy ngầm",
  headlessDesc: "Tự động bật trên Windows khi trang truyện tải ảnh bằng JavaScript.",
  cacheSection: "Bộ nhớ đệm ảnh",
  cacheUsageLabel: "Dung lượng đang dùng",
  cacheUsageDesc: (size, files) => `${size} (${files} ảnh đã lưu tạm)`,
  calculating: "Đang tính...",
  clearCache: "Xóa bộ nhớ đệm",
  clearing: "Đang xóa...",
  maxCacheLabel: (mb) => `Giới hạn tối đa (${mb} MB)`,
  toastCacheCleared: "Đã xóa bộ nhớ đệm ảnh.",
  toastCacheClearFailed: "Không thể xóa bộ nhớ đệm.",
  toastSettingsSaveFailed: "Không lưu được cài đặt.",
  dismissNotification: "Đóng thông báo",

  toastFoundOne: (title, latest) => `Chương mới: ${title} (${latest})`,
  toastFoundMany: (n) => `Có ${n} truyện có chương mới`,
  toastNoHistoryToCheck: "Chưa có truyện nào trong lịch sử để kiểm tra.",
  toastNoNewChapters: (c) => `Đã kiểm tra ${c} truyện — chưa có chương mới.`,
  toastCheckFailed: "Không thể kiểm tra chương mới lúc này.",

  appUpdatesSection: "Cập nhật ứng dụng",
  aboutLicenseLabel: "Giấy phép",
  aboutCopyright: "Bản quyền (c) 2025-2026 RtMaga (DUXGVEB).",
  aboutNoWarranty: "Phần mềm được cung cấp không kèm bất kỳ bảo hành nào, dù rõ ràng hay ngụ ý.",
  aboutViewLicense: "Xem giấy phép",
  aboutLicenseOpenFailed: "Không thể mở trang giấy phép.",
  appVersionLabel: (v) => `Phiên bản hiện tại: v${v}`,
  checkAppUpdatesLabel: "Tự kiểm tra bản phát hành mới khi mở ứng dụng",
  checkAppUpdatesDesc: "Tự động thông báo khi có phiên bản RtMaga mới hơn.",
  checkReleaseNow: "Kiểm tra bản mới",
  releaseAvailableBanner: (v) => `Đã có phiên bản RtMaga v${v}`,
  downloadUpdate: "Tải xuống",
  viewRelease: "Xem chi tiết",
  dismissUpdate: "Bỏ qua",
  releaseUpToDate: (v) => `Bạn đang dùng phiên bản mới nhất (v${v}).`,
  releaseCheckFailed: "Không thể kiểm tra bản phát hành mới lúc này.",
  releaseOpenFailed: "Không thể mở đường dẫn tải xuống.",
  updatePromptQuestion: "Bạn có muốn RtMaga tự động tải về và cài đặt bản cập nhật này ngay bây giờ không?",
  updateDataSafeNote:
    "Lịch sử đọc, tiến độ, danh sách truyện và cài đặt của bạn sẽ được tự động sao lưu và giữ nguyên.",
  updateDownloadAndInstall: "Tải và cài đặt",
  updateInstallNow: "Cài đặt ngay",
  updateLater: "Để sau",
  updateStageDownloading: "Đang tải bản cập nhật...",
  updateStageVerifying: "Đang kiểm tra toàn vẹn tệp...",
  updateStageBackingUp: "Đang sao lưu lịch sử và cài đặt...",
  updateStageInstalling: "Đang khởi chạy trình cài đặt...",
  updateStatusRestarting: "Đã mở trình cài đặt. RtMaga sẽ đóng và tự khởi động lại sau khi nâng cấp.",
  updateAndroidPermissionHint:
    "Vui lòng bật quyền 'Cài đặt ứng dụng không rõ nguồn gốc' cho RtMaga trong màn hình Cài đặt vừa mở, sau đó quay lại và nhấn 'Cài đặt ngay' (tệp đã tải sẵn).",
  updateAndroidInstallerOpened:
    "Đã mở trình cài đặt hệ thống. Xác nhận cài đặt để nâng cấp mà không mất dữ liệu.",
  toastHistoryUpdateFailed: "Không thể cập nhật lịch sử đọc.",

  errInvalidUrlTitle: "Đường dẫn không hợp lệ",
  errInvalidUrlDetail: "Vui lòng dán liên kết truyện hoặc liên kết chương hợp lệ (bắt đầu bằng https://...).",
  errBlockedTitle: (host) => `Trang ${host} yêu cầu xác minh`,
  errBlockedDetail:
    "Trang truyện đang bật xác minh bảo mật. Vui lòng mở cửa sổ để tự xác minh rồi thử lại.",
  errNotRecognizedTitle: "Không nhận diện được nội dung truyện từ liên kết này",
  errNotRecognizedDetail:
    "Vui lòng thử dán trực tiếp liên kết trang truyện hoặc trang chương, hoặc bật Trình duyệt chạy ngầm trong Cài đặt.",
  errNetworkTitle: "Không kết nối được tới trang truyện",
  errNotFoundTitle: "Không tìm thấy dữ liệu",
  errAppTitle: "Lỗi ứng dụng",
  errGenericTitle: "Đã xảy ra lỗi",

  modeVertical: "Cuộn dọc",
  verticalStyleLabel: "Kiểu cuộn dọc",
  verticalStyleDesc: "Chọn cuộn liên tục liền mạch hoặc gom nhiều trang thành từng nhóm.",
  verticalContinuous: "Cuộn liên tục",
  verticalGrouped: "Gom nhóm trang",
  snapModeLabel: "Chế độ căn dừng",
  snapNone: "Tự do",
  snapPage: "Theo trang",
  snapGroup: "Theo nhóm",
  groupSnapLabel: "Tự căn dừng theo nhóm",
  groupAlignLabel: "Căn lề nhóm trang",
  alignCenter: "Giữa khung",
  alignStart: "Đầu khung",
  dimUnfocusedLabel: "Làm tối trang ngoài vùng đọc",
  dimUnfocusedDesc: "Giảm độ sáng nhẹ cho các trang hoặc nhóm nằm ngoài vùng đang tập trung.",
  dimLevelLabel: (pct) => `Mức độ làm tối (${pct}%)`,

  proxySection: "Máy chủ trung gian (Vượt chặn vùng)",
  proxySubtitle:
    "Chỉ áp dụng bên trong RtMaga — không thay đổi cài đặt VPN hệ thống và không ảnh hưởng ứng dụng khác.",
  proxyDirect: "Trực tiếp",
  proxyEnabled: "Máy chủ trung gian",
  proxyProtocolLabel: "Giao thức",
  proxyHostLabel: "Địa chỉ máy chủ trung gian",
  proxyPortLabel: "Cổng",
  proxyUsernameLabel: "Tên đăng nhập (tùy chọn)",
  proxyPasswordLabel: "Mật khẩu (tùy chọn)",
  proxyFailClosedLabel: "Cho phép chuyển sang kết nối trực tiếp khi gặp lỗi",
  proxyFailClosedDesc:
    "Mặc định tắt (khuyên dùng) để tránh vô tình lộ địa chỉ IP thật khi máy chủ trung gian gặp sự cố.",
  proxyTestUrlLabel: "Đường dẫn kiểm tra",
  proxyTestBtn: "Kiểm tra kết nối",
  proxyTesting: "Đang kiểm tra...",
  proxyTestOk: (ms, status) =>
    status ? `Kết nối thành công (${ms} ms, HTTP ${status})` : `Kết nối thành công (${ms} ms)`,
  proxyTestFailed: (msg) => `Kiểm tra kết nối trung gian thất bại: ${msg}`,
  proxyDomainRulesTitle: "Quy tắc định tuyến theo từng nguồn truyện",
  proxyDomainRulesDesc: "Thiết lập định tuyến riêng cho từng tên miền trang truyện.",
  proxyDomainPlaceholder: "Tên miền (vd: example.com)",
  proxyRuleForceProxy: "Luôn dùng máy chủ trung gian",
  proxyRuleForceDirect: "Luôn kết nối trực tiếp",
  proxyRuleCustomProxy: "Máy chủ trung gian riêng",
  proxyAddRule: "Thêm quy tắc",
  proxyRemoveRule: "Xóa",
  proxyNoRules: "Chưa có quy tắc riêng theo nguồn nào.",

};

const zh: Dictionary = {
  brandSubtitle: "轻量漫画阅读器",
  navHome: "首页",
  navHistory: "历史",
  navSettings: "设置",
  checkUpdates: "检查更新",
  checking: "正在检查...",
  checkingProgress: (d, t) => `正在检查 (${d}/${t})`,
  checkUpdatesTooltip: "检查历史记录中漫画的新章节",
  lightMode: "浅色模式",
  darkMode: "深色模式",

  newChapters: "有新章节",
  continueReading: "继续阅读",
  viewAllHistory: "查看全部历史",
  noRecentTitle: "暂无阅读记录",

  linkPlaceholder: "粘贴漫画或章节链接",
  publicSourceHint: "粘贴公开漫画或章节链接。RtMaga 会自动识别并加载页面图片；需要登录或付费的章节将跳过。",
  fetching: "获取中",
  open: "打开",
  openVerification: "打开验证窗口",
  waitingVerification: "等待验证中...",
  toastOpeningVerify: "正在打开浏览器窗口以便手动验证...",
  toastVerifyDone: "验证完成，正在重新获取漫画...",

  badgeNew: "更新",
  chaptersBtn: "章节",
  backHome: "首页",
  refreshChapters: "刷新章节",
  refreshing: "刷新中...",
  toastChaptersUpdated: "章节列表已更新。",
  chapterCount: (n) => `共 ${n} 话`,
  continueChapter: (name) => `继续阅读 · ${name}`,
  startReading: "开始阅读",
  readFromFirst: "从第一话开始",
  chaptersHeading: "章节列表",
  filterChapters: "搜索章节...",
  newestFirst: "最新优先",
  oldestFirst: "最早优先",

  back: "返回",
  backTooltip: "返回 (Esc)",
  readingFallback: "阅读中",
  prevChapterTooltip: "上一话 (←)",
  nextChapterTooltip: "下一话 (→)",
  quickSettingsTooltip: "快捷阅读设置",
  fullscreenTooltip: "切换全屏 (F)",
  imageWidth: "图片宽度",
  fitWindow: "适应窗口",
  autoAppendNext: "自动衔接下一话",
  readerBg: "阅读器背景",
  bgDark: "深色",
  bgLight: "浅色",
  bgAppTheme: "跟随应用",
  loadingPages: "正在加载章节图片...",
  retry: "重试",
  loadingNextChapter: "正在加载下一话...",
  nextChapter: "下一话",
  reachedLatest: "已阅读至最新一话",
  failedPage: (n) => `第 ${n} 页加载失败`,
  pageAlt: (n) => `第 ${n} 页`,

  historyTitle: "阅读历史",
  historySubtitle: "系统会自动检查此处漫画的更新，删除记录将停止检查。",
  clearAll: "全部清空",
  confirmClear: "确认清空",
  cancel: "取消",
  historyEmptyTitle: "暂无历史记录",
  historyEmptyDesc: "打开任意章节后，漫画会自动出现在这里。",
  today: "今天",
  yesterday: "昨天",
  earlier: "更早",
  removeHistoryTooltip: "从历史中删除",
  toastRemovedHistory: "已从历史记录移除并停止检查更新。",
  toastClearedHistory: "已清空全部阅读历史。",

  settingsTitle: "设置",
  settingsSubtitle: "所有更改会自动保存并立即生效。",
  appearanceSection: "外观",
  languageLabel: "语言",
  languageDesc: "选择界面、设置与通知的显示语言。",
  colorThemeLabel: "颜色主题",
  colorThemeDesc: "选择浅色、深色或跟随系统主题。",
  themeSystem: "跟随系统",
  themeLight: "浅色",
  themeDark: "深色",
  readerSection: "阅读器",
  widthModeLabel: "图片宽度模式",
  widthModeDesc: "按固定像素、窗口百分比或自适应窗口显示。",
  widthPixels: "像素",
  widthPercent: "百分比",
  widthLabelPx: (px) => `宽度 (${px} px)`,
  widthLabelPct: (pct) => `宽度 (${pct}%)`,
  gapLabel: (px) => `图片间距 (${px} px)`,
  gapDesc: "设为 0 px 可实现无间隙条漫阅读。",
  preloadLabel: (n) => `预加载页数 (${n} 张)`,
  preloadDesc: "提前加载下方图片以获得更顺滑的滚动体验。",
  autoAppendDesc: "关闭后将在章末显示“下一话”按钮。",
  updatesSection: "章节更新",
  checkNow: "立即检查",
  autoCheckLabel: "自动检查历史与收藏更新",
  autoCheckDesc: "按选定周期在后台自动运行。",
  checkIntervalLabel: "检查周期",
  everyHours: (h) => `每 ${h} 小时`,
  notificationsLabel: "系统通知",
  notificationsDesc: "发现新章节时发送系统通知。",
  sourcesSection: "数据源",
  headlessLabel: "无头浏览器兜底",
  headlessDesc: "在 Windows 上遇到需要 JS 渲染的漫画网站时自动启用。",
  cacheSection: "图片缓存",
  cacheUsageLabel: "当前占用空间",
  cacheUsageDesc: (size, files) => `${size}（已缓存 ${files} 张图片）`,
  calculating: "计算中...",
  clearCache: "清除缓存",
  clearing: "清除中...",
  maxCacheLabel: (mb) => `最大缓存上限 (${mb} MB)`,
  toastCacheCleared: "图片缓存已清除。",
  toastCacheClearFailed: "无法清除图片缓存。",
  toastSettingsSaveFailed: "保存设置失败。",
  dismissNotification: "关闭通知",

  toastFoundOne: (title, latest) => `新章节：${title} (${latest})`,
  toastFoundMany: (n) => `有 ${n} 部漫画更新了新章节`,
  toastNoHistoryToCheck: "历史记录中暂无可检查的漫画。",
  toastNoNewChapters: (c) => `已检查 ${c} 部漫画，暂无更新。`,
  toastCheckFailed: "暂时无法检查更新。",

  appUpdatesSection: "应用更新",
  aboutLicenseLabel: "许可证",
  aboutCopyright: "版权所有 (c) 2025-2026 RtMaga (DUXGVEB)。",
  aboutNoWarranty: "本软件按原样提供，不附带任何明示或暗示的担保。",
  aboutViewLicense: "查看许可证",
  aboutLicenseOpenFailed: "无法打开许可证页面。",
  appVersionLabel: (v) => `当前版本：v${v}`,
  checkAppUpdatesLabel: "启动时自动检查新版本",
  checkAppUpdatesDesc: "发现更新的 RtMaga 正式版本时自动提示。",
  checkReleaseNow: "检查新版本",
  releaseAvailableBanner: (v) => `发现新版本 RtMaga v${v}`,
  downloadUpdate: "立即下载",
  viewRelease: "查看详情",
  dismissUpdate: "忽略",
  releaseUpToDate: (v) => `当前已是最新版本 (v${v})。`,
  releaseCheckFailed: "暂时无法检查新版本。",
  releaseOpenFailed: "无法打开下载链接。",
  updatePromptQuestion: "是否现在让 RtMaga 自动下载并安装此更新？",
  updateDataSafeNote: "您的阅读历史、进度、书架和设置将自动备份并完整保留。",
  updateDownloadAndInstall: "下载并安装",
  updateInstallNow: "立即安装",
  updateLater: "稍后",
  updateStageDownloading: "正在下载更新...",
  updateStageVerifying: "正在校验文件完整性...",
  updateStageBackingUp: "正在备份阅读历史与设置...",
  updateStageInstalling: "正在启动安装程序...",
  updateStatusRestarting: "安装程序已启动，RtMaga 将自动关闭并在更新后重新启动。",
  updateAndroidPermissionHint:
    "请在打开的设置页中允许 RtMaga“安装未知应用”，然后返回点击“立即安装”（安装包已下载完成）。",
  updateAndroidInstallerOpened: "已打开系统安装界面，确认安装即可保留数据升级。",
  toastHistoryUpdateFailed: "无法更新阅读历史。",

  errInvalidUrlTitle: "链接无效",
  errInvalidUrlDetail: "请粘贴有效的漫画或章节链接（以 https:// 开头）。",
  errBlockedTitle: (host) => `${host} 需要人机验证`,
  errBlockedDetail: "该网站启用了防爬虫验证，请打开浏览器窗口完成验证后重试。",
  errNotRecognizedTitle: "无法识别漫画内容",
  errNotRecognizedDetail: "请尝试粘贴漫画详情页或章节直链，或在设置中开启无头浏览器。",
  errNetworkTitle: "无法连接到网站",
  errNotFoundTitle: "未找到数据",
  errAppTitle: "应用错误",
  errGenericTitle: "发生错误",

  modeVertical: "竖向滚动",
  verticalStyleLabel: "竖向排版",
  verticalStyleDesc: "选择无缝连续长图滚动或按页分组显示。",
  verticalContinuous: "连续长图",
  verticalGrouped: "分组页面",
  snapModeLabel: "吸附对齐",
  snapNone: "自由",
  snapPage: "按页",
  snapGroup: "按组",
  groupSnapLabel: "按组吸附对齐",
  groupAlignLabel: "分组对齐方式",
  alignCenter: "居中",
  alignStart: "靠前/顶部",
  dimUnfocusedLabel: "调暗非聚焦页面",
  dimUnfocusedDesc: "柔和压暗当前阅读焦点之外的页面或分组。",
  dimLevelLabel: (pct) => `调暗强度 (${pct}%)`,

  proxySection: "应用内代理（突破地区限制）",
  proxySubtitle: "仅作用于 RtMaga 内部请求，不更改系统网络或影响其他应用。",
  proxyDirect: "直连",
  proxyEnabled: "代理模式",
  proxyProtocolLabel: "协议",
  proxyHostLabel: "代理地址",
  proxyPortLabel: "端口",
  proxyUsernameLabel: "用户名（可选）",
  proxyPasswordLabel: "密码（可选）",
  proxyFailClosedLabel: "代理失败时允许回退直连",
  proxyFailClosedDesc: "默认关闭（推荐），防止代理异常时意外暴露真实 IP。",
  proxyTestUrlLabel: "测试网址",
  proxyTestBtn: "测试连接",
  proxyTesting: "测试中...",
  proxyTestOk: (ms, status) =>
    status ? `代理连接成功 (${ms} ms, HTTP ${status})` : `代理连接成功 (${ms} ms)`,
  proxyTestFailed: (msg) => `代理测试失败：${msg}`,
  proxyDomainRulesTitle: "按来源域名路由规则",
  proxyDomainRulesDesc: "为特定漫画网站域名设置独立代理规则。",
  proxyDomainPlaceholder: "域名（如 example.com）",
  proxyRuleForceProxy: "强制代理",
  proxyRuleForceDirect: "强制直连",
  proxyRuleCustomProxy: "自定义代理",
  proxyAddRule: "添加规则",
  proxyRemoveRule: "移除",
  proxyNoRules: "暂未配置独立域名规则。",

};

const ja: Dictionary = {
  brandSubtitle: "軽量マンガリーダー",
  navHome: "ホーム",
  navHistory: "履歴",
  navSettings: "設定",
  checkUpdates: "更新を確認",
  checking: "確認中...",
  checkingProgress: (d, t) => `確認中 (${d}/${t})`,
  checkUpdatesTooltip: "履歴にある作品の最新話を確認します",
  lightMode: "ライトモード",
  darkMode: "ダークモード",

  newChapters: "新着チャプター",
  continueReading: "続きを読む",
  viewAllHistory: "履歴をすべて見る",
  noRecentTitle: "最近読んだ作品はありません",

  linkPlaceholder: "作品またはチャプターの URL を貼り付け",
  publicSourceHint: "公開中の作品またはチャプターのリンクを貼り付けてください。ページ画像を自動検出して読み込みます。ログインや支払いが必要な話はスキップします。",
  fetching: "取得中",
  open: "開く",
  openVerification: "認証ウィンドウを開く",
  waitingVerification: "認証を待機中...",
  toastOpeningVerify: "手動認証用のブラウザウィンドウを開いています...",
  toastVerifyDone: "認証が完了しました。再取得しています...",

  badgeNew: "新着",
  chaptersBtn: "話一覧",
  backHome: "ホーム",
  refreshChapters: "話一覧を更新",
  refreshing: "更新中...",
  toastChaptersUpdated: "チャプター一覧を更新しました。",
  chapterCount: (n) => `全 ${n} 話`,
  continueChapter: (name) => `続きを読む · ${name}`,
  startReading: "最初から読む",
  readFromFirst: "第1話から読む",
  chaptersHeading: "チャプター一覧",
  filterChapters: "チャプターを検索...",
  newestFirst: "新しい順",
  oldestFirst: "古い順",

  back: "戻る",
  backTooltip: "戻る (Esc)",
  readingFallback: "閲覧中",
  prevChapterTooltip: "前の話 (←)",
  nextChapterTooltip: "次の話 (→)",
  quickSettingsTooltip: "クイック設定",
  fullscreenTooltip: "全画面切替 (F)",
  imageWidth: "画像の幅",
  fitWindow: "ウィンドウに合わせる",
  autoAppendNext: "次の話を自動で繋げる",
  readerBg: "リーダー背景",
  bgDark: "ダーク",
  bgLight: "ライト",
  bgAppTheme: "アプリに合わせる",
  loadingPages: "ページを読み込み中...",
  retry: "再試行",
  loadingNextChapter: "次の話を読み込み中...",
  nextChapter: "次の話へ",
  reachedLatest: "最新話まで読み終わりました",
  failedPage: (n) => `${n} ページ目の読み込みに失敗しました`,
  pageAlt: (n) => `ページ ${n}`,

  historyTitle: "閲覧履歴",
  historySubtitle: "ここにある作品は自動で新着確認されます。履歴から削除すると確認を停止します。",
  clearAll: "すべて削除",
  confirmClear: "削除を確定",
  cancel: "キャンセル",
  historyEmptyTitle: "履歴はありません",
  historyEmptyDesc: "チャプターを開くと自動的にここへ記録されます。",
  today: "今日",
  yesterday: "昨日",
  earlier: "それ以前",
  removeHistoryTooltip: "履歴から削除",
  toastRemovedHistory: "履歴から削除し、更新確認を停止しました。",
  toastClearedHistory: "すべての履歴を削除しました。",

  settingsTitle: "設定",
  settingsSubtitle: "すべての変更は自動保存され、すぐに反映されます。",
  appearanceSection: "外観",
  languageLabel: "言語",
  languageDesc: "画面・設定・通知の表示言語を選択します。",
  colorThemeLabel: "カラーテーマ",
  colorThemeDesc: "ライト、ダーク、またはシステム設定に従います。",
  themeSystem: "システム",
  themeLight: "ライト",
  themeDark: "ダーク",
  readerSection: "リーダー",
  widthModeLabel: "画像幅モード",
  widthModeDesc: "固定ピクセル、画面比率、またはウィンドウ幅に合わせます。",
  widthPixels: "ピクセル",
  widthPercent: "パーセント",
  widthLabelPx: (px) => `幅 (${px} px)`,
  widthLabelPct: (pct) => `幅 (${pct}%)`,
  gapLabel: (px) => `画像の間隔 (${px} px)`,
  gapDesc: "0 px にすると縦スクロールで隙間なく表示されます。",
  preloadLabel: (n) => `先読み枚数 (${n} 枚)`,
  preloadDesc: "スクロール先の画像を事前に読み込んで滑らかにします。",
  autoAppendDesc: "オフにすると末尾に「次の話へ」ボタンを表示します。",
  updatesSection: "新着確認",
  checkNow: "今すぐ確認",
  autoCheckLabel: "履歴・ブックマークを自動確認",
  autoCheckDesc: "指定した間隔でバックグラウンド確認します。",
  checkIntervalLabel: "確認間隔",
  everyHours: (h) => `${h} 時間ごと`,
  notificationsLabel: "デスクトップ通知",
  notificationsDesc: "新着チャプターが見つかった時に通知を表示します。",
  sourcesSection: "データソース",
  headlessLabel: "ヘッドレスブラウザ補助",
  headlessDesc: "Windows で JS 描画が必要なサイトの場合に自動使用します。",
  cacheSection: "画像キャッシュ",
  cacheUsageLabel: "現在の使用容量",
  cacheUsageDesc: (size, files) => `${size}（${files} 枚の画像）`,
  calculating: "計算中...",
  clearCache: "キャッシュ削除",
  clearing: "削除中...",
  maxCacheLabel: (mb) => `最大キャッシュ容量 (${mb} MB)`,
  toastCacheCleared: "画像キャッシュを削除しました。",
  toastCacheClearFailed: "キャッシュの削除に失敗しました。",
  toastSettingsSaveFailed: "設定の保存に失敗しました。",
  dismissNotification: "通知を閉じる",

  toastFoundOne: (title, latest) => `新着: ${title} (${latest})`,
  toastFoundMany: (n) => `${n} 作品に新しいチャプターがあります`,
  toastNoHistoryToCheck: "確認対象の履歴がまだありません。",
  toastNoNewChapters: (c) => `${c} 作品を確認しました — 新着はありません。`,
  toastCheckFailed: "更新確認に失敗しました。",

  appUpdatesSection: "アプリの更新",
  aboutLicenseLabel: "ライセンス",
  aboutCopyright: "Copyright (c) 2025-2026 RtMaga (DUXGVEB).",
  aboutNoWarranty: "本ソフトウェアは無保証で提供され、明示または黙示のいかなる保証もありません。",
  aboutViewLicense: "ライセンスを表示",
  aboutLicenseOpenFailed: "ライセンスページを開けませんでした。",
  appVersionLabel: (v) => `現在のバージョン: v${v}`,
  checkAppUpdatesLabel: "起動時に新しいリリースを自動確認",
  checkAppUpdatesDesc: "新しい RtMaga が公開されたときに自動で通知します。",
  checkReleaseNow: "リリースを確認",
  releaseAvailableBanner: (v) => `RtMaga v${v} が利用可能です`,
  downloadUpdate: "ダウンロード",
  viewRelease: "リリースを見る",
  dismissUpdate: "閉じる",
  releaseUpToDate: (v) => `最新バージョン (v${v}) を使用中です。`,
  releaseCheckFailed: "現在リリース情報を確認できません。",
  releaseOpenFailed: "リリースリンクを開けませんでした。",
  updatePromptQuestion: "RtMaga でこのアップデートを自動ダウンロードしてインストールしますか？",
  updateDataSafeNote: "閲覧履歴・進捗・設定は自動的にバックアップされ、そのまま保持されます。",
  updateDownloadAndInstall: "ダウンロードしてインストール",
  updateInstallNow: "今すぐインストール",
  updateLater: "あとで",
  updateStageDownloading: "アップデートをダウンロード中...",
  updateStageVerifying: "ファイルの整合性を検証中...",
  updateStageBackingUp: "履歴と設定をバックアップ中...",
  updateStageInstalling: "インストーラーを起動中...",
  updateStatusRestarting: "インストーラーを起動しました。完了後に自動で再起動します。",
  updateAndroidPermissionHint:
    "開いた設定画面で RtMaga に「不明なアプリのインストール」を許可してから戻り、「今すぐインストール」を押してください（ダウンロード済み）。",
  updateAndroidInstallerOpened:
    "システムのインストーラーを開きました。そのまま更新してもデータは保持されます。",
  toastHistoryUpdateFailed: "履歴を更新できませんでした。",

  errInvalidUrlTitle: "無効な URL",
  errInvalidUrlDetail: "https:// から始まる有効な作品・話リンクを貼り付けてください。",
  errBlockedTitle: (host) => `${host} で認証が必要です`,
  errBlockedDetail:
    "ボット対策が有効です。ブラウザウィンドウで認証後に再試行してください。",
  errNotRecognizedTitle: "マンガを認識できませんでした",
  errNotRecognizedDetail:
    "作品ページまたは話ページを直接貼るか、設定でヘッドレスブラウザを有効にしてください。",
  errNetworkTitle: "サイトに接続できませんでした",
  errNotFoundTitle: "データが見つかりません",
  errAppTitle: "アプリエラー",
  errGenericTitle: "エラーが発生しました",

  modeVertical: "縦スクロール",
  verticalStyleLabel: "縦レイアウト",
  verticalStyleDesc: "連続スクロールまたは複数ページをまとめたグループ表示を選択します。",
  verticalContinuous: "連続表示",
  verticalGrouped: "グループ表示",
  snapModeLabel: "スナップ動作",
  snapNone: "自由",
  snapPage: "ページ",
  snapGroup: "グループ",
  groupSnapLabel: "グループ単位でスナップ",
  groupAlignLabel: "グループ配置",
  alignCenter: "中央",
  alignStart: "先頭",
  dimUnfocusedLabel: "フォーカス外を暗くする",
  dimUnfocusedDesc: "現在読んでいる領域以外のページを控えめに暗くします。",
  dimLevelLabel: (pct) => `暗さレベル (${pct}%)`,

  proxySection: "アプリ内プロキシ（地域制限回避）",
  proxySubtitle: "RtMaga 内の通信のみ対象。OS の VPN 設定や他アプリには影響しません。",
  proxyDirect: "直接接続",
  proxyEnabled: "プロキシ",
  proxyProtocolLabel: "プロトコル",
  proxyHostLabel: "プロキシホスト",
  proxyPortLabel: "ポート",
  proxyUsernameLabel: "ユーザー名（任意）",
  proxyPasswordLabel: "パスワード（任意）",
  proxyFailClosedLabel: "プロキシ失敗時に直接接続へフォールバック",
  proxyFailClosedDesc:
    "既定ではオフ（推奨）。プロキシ障害時に実 IP が漏れるのを防ぎます。",
  proxyTestUrlLabel: "テスト URL",
  proxyTestBtn: "接続テスト",
  proxyTesting: "テスト中...",
  proxyTestOk: (ms, status) =>
    status ? `プロキシ接続成功 (${ms} ms, HTTP ${status})` : `プロキシ接続成功 (${ms} ms)`,
  proxyTestFailed: (msg) => `プロキシテスト失敗: ${msg}`,
  proxyDomainRulesTitle: "ドメイン別ルーティング",
  proxyDomainRulesDesc: "特定のマンガサイトのドメインごとに接続方法を指定します。",
  proxyDomainPlaceholder: "ドメイン (例: example.com)",
  proxyRuleForceProxy: "常にプロキシ",
  proxyRuleForceDirect: "常に直接",
  proxyRuleCustomProxy: "カスタムプロキシ",
  proxyAddRule: "ルール追加",
  proxyRemoveRule: "削除",
  proxyNoRules: "ドメイン別の個別ルールはありません。",

};

const ru: Dictionary = {
  brandSubtitle: "Лёгкая читалка манги",
  navHome: "Главная",
  navHistory: "История",
  navSettings: "Настройки",
  checkUpdates: "Проверить главы",
  checking: "Проверка...",
  checkingProgress: (d, t) => `Проверка (${d}/${t})`,
  checkUpdatesTooltip: "Проверить новые главы для манги из истории",
  lightMode: "Светлая тема",
  darkMode: "Тёмная тема",

  newChapters: "Новые главы",
  continueReading: "Продолжить чтение",
  viewAllHistory: "Вся история",
  noRecentTitle: "Недавней манги пока нет",

  linkPlaceholder: "Вставьте ссылку на мангу или главу",
  publicSourceHint: "Вставьте ссылку на общедоступную мангу или главу. RtMaga автоматически найдёт и загрузит изображения страниц. Главы с обязательным входом или оплатой пропускаются.",
  fetching: "Загрузка",
  open: "Открыть",
  openVerification: "Открыть окно проверки",
  waitingVerification: "Ожидание проверки...",
  toastOpeningVerify: "Открывается окно браузера для ручной проверки...",
  toastVerifyDone: "Проверка завершена. Повторная загрузка...",

  badgeNew: "Новое",
  chaptersBtn: "Главы",
  backHome: "Главная",
  refreshChapters: "Обновить главы",
  refreshing: "Обновление...",
  toastChaptersUpdated: "Список глав обновлён.",
  chapterCount: (n) => `Глав: ${n}`,
  continueChapter: (name) => `Продолжить · ${name}`,
  startReading: "Начать чтение",
  readFromFirst: "Читать с 1-й главы",
  chaptersHeading: "Главы",
  filterChapters: "Поиск главы...",
  newestFirst: "Сначала новые",
  oldestFirst: "Сначала старые",

  back: "Назад",
  backTooltip: "Назад (Esc)",
  readingFallback: "Чтение",
  prevChapterTooltip: "Предыдущая глава (←)",
  nextChapterTooltip: "Следующая глава (→)",
  quickSettingsTooltip: "Быстрые настройки",
  fullscreenTooltip: "Полный экран (F)",
  imageWidth: "Ширина страниц",
  fitWindow: "По ширине окна",
  autoAppendNext: "Автоподгрузка следующей главы",
  readerBg: "Фон читалки",
  bgDark: "Тёмный",
  bgLight: "Светлый",
  bgAppTheme: "Как в теме",
  loadingPages: "Загрузка страниц главы...",
  retry: "Повторить",
  loadingNextChapter: "Загрузка следующей главы...",
  nextChapter: "Следующая глава",
  reachedLatest: "Вы дочитали до последней главы",
  failedPage: (n) => `Не удалось загрузить страницу ${n}`,
  pageAlt: (n) => `Страница ${n}`,

  historyTitle: "История чтения",
  historySubtitle:
    "Новые главы автоматически проверяются для манги из этого списка. Удаление останавливает проверку.",
  clearAll: "Очистить всё",
  confirmClear: "Подтвердить",
  cancel: "Отмена",
  historyEmptyTitle: "История пуста",
  historyEmptyDesc: "Манга появится здесь сразу после открытия первой главы.",
  today: "Сегодня",
  yesterday: "Вчера",
  earlier: "Ранее",
  removeHistoryTooltip: "Удалить из истории",
  toastRemovedHistory: "Удалено из истории, проверка обновлений остановлена.",
  toastClearedHistory: "История чтения очищена.",

  settingsTitle: "Настройки",
  settingsSubtitle: "Все изменения сохраняются автоматически и применяются сразу.",
  appearanceSection: "Внешний вид",
  languageLabel: "Язык",
  languageDesc: "Выберите язык интерфейса, настроек и уведомлений.",
  colorThemeLabel: "Цветовая тема",
  colorThemeDesc: "Светлая, тёмная или по системным настройкам.",
  themeSystem: "Системная",
  themeLight: "Светлая",
  themeDark: "Тёмная",
  readerSection: "Читалка",
  widthModeLabel: "Режим ширины страниц",
  widthModeDesc: "Фиксированная ширина в пикселях, процентах или по окну.",
  widthPixels: "Пиксели",
  widthPercent: "Проценты",
  widthLabelPx: (px) => `Ширина (${px} px)`,
  widthLabelPct: (pct) => `Ширина (${pct}%)`,
  gapLabel: (px) => `Отступ между страницами (${px} px)`,
  gapDesc: "0 px — бесшовная вертикальная лента.",
  preloadLabel: (n) => `Предзагрузка (${n} стр.)`,
  preloadDesc: "Загружает следующие страницы заранее для плавной прокрутки.",
  autoAppendDesc: "Если выключено, в конце главы появится кнопка перехода.",
  updatesSection: "Обновления глав",
  checkNow: "Проверить сейчас",
  autoCheckLabel: "Автопроверка истории и закладок",
  autoCheckDesc: "Выполняется в фоне через выбранный интервал.",
  checkIntervalLabel: "Интервал проверки",
  everyHours: (h) => `Каждые ${h} ч.`,
  notificationsLabel: "Уведомления ОС",
  notificationsDesc: "Показывать уведомление при выходе новых глав.",
  sourcesSection: "Источники",
  headlessLabel: "Фоновый браузер",
  headlessDesc: "Автоматически используется на Windows для сайтов с JS-рендерингом.",
  cacheSection: "Кэш изображений",
  cacheUsageLabel: "Занято на диске",
  cacheUsageDesc: (size, files) => `${size} (файлов: ${files})`,
  calculating: "Подсчёт...",
  clearCache: "Очистить кэш",
  clearing: "Очистка...",
  maxCacheLabel: (mb) => `Максимум кэша (${mb} МБ)`,
  toastCacheCleared: "Кэш изображений очищен.",
  toastCacheClearFailed: "Не удалось очистить кэш.",
  toastSettingsSaveFailed: "Не удалось сохранить настройки.",
  dismissNotification: "Закрыть уведомление",

  toastFoundOne: (title, latest) => `Новая глава: ${title} (${latest})`,
  toastFoundMany: (n) => `Новые главы у ${n} манг`,
  toastNoHistoryToCheck: "В истории пока нет манги для проверки.",
  toastNoNewChapters: (c) => `Проверено: ${c} — новых глав пока нет.`,
  toastCheckFailed: "Не удалось проверить обновления.",

  appUpdatesSection: "Обновления приложения",
  aboutLicenseLabel: "Лицензия",
  aboutCopyright: "Copyright (c) 2025-2026 RtMaga (DUXGVEB).",
  aboutNoWarranty: "Программа предоставляется без каких-либо гарантий, явных или подразумеваемых.",
  aboutViewLicense: "Открыть лицензию",
  aboutLicenseOpenFailed: "Не удалось открыть страницу лицензии.",
  appVersionLabel: (v) => `Текущая версия: v${v}`,
  checkAppUpdatesLabel: "Проверять новые релизы при запуске",
  checkAppUpdatesDesc: "Автоматически уведомлять о выходе новой версии RtMaga.",
  checkReleaseNow: "Проверить релиз",
  releaseAvailableBanner: (v) => `Доступна новая версия RtMaga v${v}`,
  downloadUpdate: "Скачать",
  viewRelease: "Подробнее",
  dismissUpdate: "Скрыть",
  releaseUpToDate: (v) => `Установлена последняя версия (v${v}).`,
  releaseCheckFailed: "Не удалось проверить наличие новых релизов.",
  releaseOpenFailed: "Не удалось открыть ссылку на релиз.",
  updatePromptQuestion: "Скачать и установить это обновление автоматически прямо сейчас?",
  updateDataSafeNote:
    "История чтения, прогресс и настройки автоматически сохраняются и останутся нетронутыми.",
  updateDownloadAndInstall: "Скачать и установить",
  updateInstallNow: "Установить сейчас",
  updateLater: "Позже",
  updateStageDownloading: "Загрузка обновления...",
  updateStageVerifying: "Проверка целостности файла...",
  updateStageBackingUp: "Резервное копирование истории и настроек...",
  updateStageInstalling: "Запуск установщика...",
  updateStatusRestarting: "Установщик запущен. RtMaga закроется и перезапустится автоматически.",
  updateAndroidPermissionHint:
    "Разрешите RtMaga «Установку неизвестных приложений» в открывшихся настройках, затем вернитесь и нажмите «Установить сейчас» (файл уже загружен).",
  updateAndroidInstallerOpened:
    "Открыт системный установщик. Подтвердите установку — ваши данные сохранятся.",
  toastHistoryUpdateFailed: "Не удалось обновить историю чтения.",

  errInvalidUrlTitle: "Некорректная ссылка",
  errInvalidUrlDetail: "Вставьте корректную ссылку на мангу или главу (начинается с https://...).",
  errBlockedTitle: (host) => `${host} требует подтверждения`,
  errBlockedDetail:
    "На сайте включена защита от ботов. Пройдите проверку в открывшемся окне и повторите.",
  errNotRecognizedTitle: "Не удалось распознать мангу",
  errNotRecognizedDetail:
    "Попробуйте прямую ссылку на мангу/главу или включите фоновый браузер в настройках.",
  errNetworkTitle: "Ошибка подключения к сайту",
  errNotFoundTitle: "Не найдено",
  errAppTitle: "Ошибка приложения",
  errGenericTitle: "Произошла ошибка",

  modeVertical: "Вертикальный",
  verticalStyleLabel: "Вертикальная раскладка",
  verticalStyleDesc: "Бесшовная лента или группировка нескольких страниц.",
  verticalContinuous: "Непрерывная лента",
  verticalGrouped: "Группы страниц",
  snapModeLabel: "Привязка (Snap)",
  snapNone: "Свободно",
  snapPage: "Страница",
  snapGroup: "Группа",
  groupSnapLabel: "Привязка к группам",
  groupAlignLabel: "Выравнивание групп",
  alignCenter: "По центру",
  alignStart: "По верху / началу",
  dimUnfocusedLabel: "Затемнять неактивные страницы",
  dimUnfocusedDesc: "Мягко затемнять страницы вне текущей области чтения.",
  dimLevelLabel: (pct) => `Интенсивность затемнения (${pct}%)`,

  proxySection: "Встроенный прокси (обход геоблокировок)",
  proxySubtitle: "Только внутри RtMaga — не изменяет системный VPN и другие приложения.",
  proxyDirect: "Напрямую",
  proxyEnabled: "Прокси",
  proxyProtocolLabel: "Протокол",
  proxyHostLabel: "Хост прокси",
  proxyPortLabel: "Порт",
  proxyUsernameLabel: "Логин (необязательно)",
  proxyPasswordLabel: "Пароль (необязательно)",
  proxyFailClosedLabel: "Разрешить прямой переход при сбое прокси",
  proxyFailClosedDesc: "Выключено по умолчанию (рекомендуется), чтобы не раскрыть реальный IP.",
  proxyTestUrlLabel: "Тестовый URL",
  proxyTestBtn: "Проверить соединение",
  proxyTesting: "Проверка...",
  proxyTestOk: (ms, status) =>
    status ? `Подключено через прокси (${ms} мс, HTTP ${status})` : `Подключено (${ms} мс)`,
  proxyTestFailed: (msg) => `Ошибка прокси: ${msg}`,
  proxyDomainRulesTitle: "Правила по доменам",
  proxyDomainRulesDesc: "Индивидуальные правила маршрутизации для отдельных сайтов.",
  proxyDomainPlaceholder: "Домен (напр. example.com)",
  proxyRuleForceProxy: "Всегда прокси",
  proxyRuleForceDirect: "Всегда напрямую",
  proxyRuleCustomProxy: "Свой прокси",
  proxyAddRule: "Добавить",
  proxyRemoveRule: "Удалить",
  proxyNoRules: "Индивидуальных правил для доменов нет.",

};

const ko: Dictionary = {
  brandSubtitle: "깔끔한 만화 리더",
  navHome: "홈",
  navHistory: "기록",
  navSettings: "설정",
  checkUpdates: "업데이트 확인",
  checking: "확인 중...",
  checkingProgress: (d, t) => `확인 중 (${d}/${t})`,
  checkUpdatesTooltip: "기록에 있는 만화의 새 챕터를 확인합니다",
  lightMode: "라이트 모드",
  darkMode: "다크 모드",

  newChapters: "새 챕터",
  continueReading: "이어서 읽기",
  viewAllHistory: "전체 기록 보기",
  noRecentTitle: "최근 읽은 만화가 없습니다",

  linkPlaceholder: "만화 또는 챕터 URL 붙여넣기",
  publicSourceHint: "공개 만화 또는 챕터 링크를 붙여넣으세요. 페이지 이미지를 자동으로 찾아 불러오며, 로그인이나 결제가 필요한 챕터는 건너뜁니다.",
  fetching: "불러오는 중",
  open: "열기",
  openVerification: "인증 창 열기",
  waitingVerification: "인증 대기 중...",
  toastOpeningVerify: "수동 인증을 위해 브라우저 창을 여는 중...",
  toastVerifyDone: "인증 완료. 만화를 다시 불러오는 중...",

  badgeNew: "새 글",
  chaptersBtn: "목록",
  backHome: "홈",
  refreshChapters: "목록 새로고침",
  refreshing: "새로고침 중...",
  toastChaptersUpdated: "챕터 목록을 업데이트했습니다.",
  chapterCount: (n) => `총 ${n}화`,
  continueChapter: (name) => `이어서 읽기 · ${name}`,
  startReading: "처음부터 읽기",
  readFromFirst: "1화부터 읽기",
  chaptersHeading: "챕터 목록",
  filterChapters: "챕터 검색...",
  newestFirst: "최신순",
  oldestFirst: "오래된순",

  back: "뒤로",
  backTooltip: "뒤로 (Esc)",
  readingFallback: "읽는 중",
  prevChapterTooltip: "이전 챕터 (←)",
  nextChapterTooltip: "다음 챕터 (→)",
  quickSettingsTooltip: "빠른 리더 설정",
  fullscreenTooltip: "전체 화면 전환 (F)",
  imageWidth: "이미지 너비",
  fitWindow: "창에 맞추기",
  autoAppendNext: "다음 챕터 자동 이어붙이기",
  readerBg: "리더 배경",
  bgDark: "다크",
  bgLight: "라이트",
  bgAppTheme: "앱 테마",
  loadingPages: "페이지 불러오는 중...",
  retry: "다시 시도",
  loadingNextChapter: "다음 챕터 불러오는 중...",
  nextChapter: "다음 챕터",
  reachedLatest: "최신 챕터까지 모두 읽었습니다",
  failedPage: (n) => `${n}페이지 로드 실패`,
  pageAlt: (n) => `${n}페이지`,

  historyTitle: "읽기 기록",
  historySubtitle: "여기에 있는 만화는 자동으로 새 챕터를 확인합니다. 삭제하면 확인이 중지됩니다.",
  clearAll: "전체 삭제",
  confirmClear: "삭제 확인",
  cancel: "취소",
  historyEmptyTitle: "기록이 비어 있습니다",
  historyEmptyDesc: "첫 챕터를 열면 여기에 자동으로 표시됩니다.",
  today: "오늘",
  yesterday: "어제",
  earlier: "이전",
  removeHistoryTooltip: "기록에서 삭제",
  toastRemovedHistory: "기록에서 삭제하고 업데이트 확인을 중지했습니다.",
  toastClearedHistory: "모든 읽기 기록을 삭제했습니다.",

  settingsTitle: "설정",
  settingsSubtitle: "모든 변경 사항은 자동으로 저장되며 즉시 적용됩니다.",
  appearanceSection: "화면",
  languageLabel: "언어",
  languageDesc: "메뉴, 설정 및 알림에 표시될 언어를 선택합니다.",
  colorThemeLabel: "색상 테마",
  colorThemeDesc: "라이트, 다크 또는 시스템 설정을 따릅니다.",
  themeSystem: "시스템",
  themeLight: "라이트",
  themeDark: "다크",
  readerSection: "리더",
  widthModeLabel: "이미지 너비 모드",
  widthModeDesc: "고정 픽셀, 화면 비율 또는 창 맞춤을 선택합니다.",
  widthPixels: "픽셀",
  widthPercent: "퍼센트",
  widthLabelPx: (px) => `너비 (${px} px)`,
  widthLabelPct: (pct) => `너비 (${pct}%)`,
  gapLabel: (px) => `페이지 간격 (${px} px)`,
  gapDesc: "0 px로 설정하면 세로로 빈틈없이 이어집니다.",
  preloadLabel: (n) => `미리 불러오기 (${n}장)`,
  preloadDesc: "아래 페이지를 미리 로드하여 스크롤을 부드럽게 합니다.",
  autoAppendDesc: "끄면 챕터 끝에 '다음 챕터' 버튼이 표시됩니다.",
  updatesSection: "챕터 업데이트",
  checkNow: "지금 확인",
  autoCheckLabel: "기록 및 북마크 자동 확인",
  autoCheckDesc: "설정한 주기로 백그라운드에서 확인합니다.",
  checkIntervalLabel: "확인 주기",
  everyHours: (h) => `${h}시간마다`,
  notificationsLabel: "시스템 알림",
  notificationsDesc: "새 챕터가 발견되면 알림을 표시합니다.",
  sourcesSection: "소스",
  headlessLabel: "헤드리스 브라우저 보조",
  headlessDesc: "Windows에서 JS 렌더링이 필요한 사이트에 자동으로 사용됩니다.",
  cacheSection: "이미지 캐시",
  cacheUsageLabel: "현재 사용량",
  cacheUsageDesc: (size, files) => `${size} (캐시된 이미지 ${files}개)`,
  calculating: "계산 중...",
  clearCache: "캐시 비우기",
  clearing: "비우는 중...",
  maxCacheLabel: (mb) => `최대 캐시 용량 (${mb} MB)`,
  toastCacheCleared: "이미지 캐시를 비웠습니다.",
  toastCacheClearFailed: "캐시를 비우지 못했습니다.",
  toastSettingsSaveFailed: "설정을 저장하지 못했습니다.",
  dismissNotification: "알림 닫기",

  toastFoundOne: (title, latest) => `새 챕터: ${title} (${latest})`,
  toastFoundMany: (n) => `${n}개의 만화에 새 챕터가 있습니다`,
  toastNoHistoryToCheck: "확인할 기록이 아직 없습니다.",
  toastNoNewChapters: (c) => `${c}개 확인 완료 — 새 챕터가 없습니다.`,
  toastCheckFailed: "지금은 업데이트를 확인할 수 없습니다.",

  appUpdatesSection: "앱 업데이트",
  aboutLicenseLabel: "라이선스",
  aboutCopyright: "Copyright (c) 2025-2026 RtMaga (DUXGVEB).",
  aboutNoWarranty: "이 소프트웨어는 명시적이거나 묵시적인 어떠한 보증도 없이 제공됩니다.",
  aboutViewLicense: "라이선스 보기",
  aboutLicenseOpenFailed: "라이선스 페이지를 열 수 없습니다.",
  appVersionLabel: (v) => `현재 버전: v${v}`,
  checkAppUpdatesLabel: "시작 시 새 릴리스 자동 확인",
  checkAppUpdatesDesc: "새로운 RtMaga 버전이 출시되면 자동으로 알려줍니다.",
  checkReleaseNow: "릴리스 확인",
  releaseAvailableBanner: (v) => `RtMaga v${v} 업데이트가 있습니다`,
  downloadUpdate: "다운로드",
  viewRelease: "자세히 보기",
  dismissUpdate: "닫기",
  releaseUpToDate: (v) => `최신 버전(v${v})을 사용 중입니다.`,
  releaseCheckFailed: "지금은 새 릴리스를 확인할 수 없습니다.",
  releaseOpenFailed: "릴리스 링크를 열 수 없습니다.",
  updatePromptQuestion: "지금 RtMaga가 이 업데이트를 자동으로 다운로드하고 설치할까요?",
  updateDataSafeNote: "읽기 기록, 진행 상황 및 설정이 자동으로 백업되어 그대로 유지됩니다.",
  updateDownloadAndInstall: "다운로드 및 설치",
  updateInstallNow: "지금 설치",
  updateLater: "나중에",
  updateStageDownloading: "업데이트 다운로드 중...",
  updateStageVerifying: "파일 무결성 확인 중...",
  updateStageBackingUp: "기록 및 설정 백업 중...",
  updateStageInstalling: "설치 프로그램 실행 중...",
  updateStatusRestarting: "설치 프로그램이 시작되었습니다. 완료 후 RtMaga가 자동으로 다시 시작됩니다.",
  updateAndroidPermissionHint:
    "열린 설정 화면에서 RtMaga의 '알 수 없는 앱 설치'를 허용한 뒤 돌아와 '지금 설치'를 누르세요 (파일은 이미 다운로드됨).",
  updateAndroidInstallerOpened:
    "시스템 설치 화면이 열렸습니다. 설치를 확인하면 데이터가 유지된 상태로 업그레이드됩니다.",
  toastHistoryUpdateFailed: "읽기 기록을 업데이트하지 못했습니다.",

  errInvalidUrlTitle: "잘못된 URL",
  errInvalidUrlDetail: "https:// 로 시작하는 유효한 만화 또는 챕터 링크를 붙여넣어 주세요.",
  errBlockedTitle: (host) => `${host}에서 인증이 필요합니다`,
  errBlockedDetail:
    "봇 차단이 활성화되어 있습니다. 브라우저 창에서 인증을 완료한 뒤 다시 시도하세요.",
  errNotRecognizedTitle: "만화 콘텐츠를 인식하지 못했습니다",
  errNotRecognizedDetail:
    "작품 또는 챕터 링크를 직접 붙여넣거나 설정에서 헤드리스 브라우저를 켜 보세요.",
  errNetworkTitle: "사이트에 연결할 수 없습니다",
  errNotFoundTitle: "찾을 수 없음",
  errAppTitle: "애플리케이션 오류",
  errGenericTitle: "오류가 발생했습니다",

  modeVertical: "세로 스크롤",
  verticalStyleLabel: "세로 레이아웃",
  verticalStyleDesc: "연속 스크롤 또는 여러 페이지를 묶어 보는 그룹 표시를 선택합니다.",
  verticalContinuous: "연속 스크롤",
  verticalGrouped: "페이지 그룹",
  snapModeLabel: "스냅 동작",
  snapNone: "자유",
  snapPage: "페이지",
  snapGroup: "그룹",
  groupSnapLabel: "그룹 단위 스냅",
  groupAlignLabel: "그룹 정렬",
  alignCenter: "가운데",
  alignStart: "상단 / 시작",
  dimUnfocusedLabel: "비초점 페이지 어둡게",
  dimUnfocusedDesc: "현재 읽고 있는 영역 바깥의 페이지를 은은하게 어둡게 합니다.",
  dimLevelLabel: (pct) => `어두움 강도 (${pct}%)`,

  proxySection: "앱 내 프록시 (지역 차단 우회)",
  proxySubtitle: "RtMaga 내부 요청에만 적용되며 시스템 VPN이나 다른 앱에는 영향을 주지 않습니다.",
  proxyDirect: "직접 연결",
  proxyEnabled: "프록시",
  proxyProtocolLabel: "프로토콜",
  proxyHostLabel: "프록시 호스트",
  proxyPortLabel: "포트",
  proxyUsernameLabel: "사용자 이름 (선택)",
  proxyPasswordLabel: "비밀번호 (선택)",
  proxyFailClosedLabel: "프록시 오류 시 직접 연결로 폴백 허용",
  proxyFailClosedDesc: "실제 IP 노출을 방지하기 위해 기본값은 꺼짐(권장)입니다.",
  proxyTestUrlLabel: "테스트 URL",
  proxyTestBtn: "연결 테스트",
  proxyTesting: "테스트 중...",
  proxyTestOk: (ms, status) =>
    status ? `프록시 연결 성공 (${ms} ms, HTTP ${status})` : `프록시 연결 성공 (${ms} ms)`,
  proxyTestFailed: (msg) => `프록시 테스트 실패: ${msg}`,
  proxyDomainRulesTitle: "소스별 도메인 규칙",
  proxyDomainRulesDesc: "특정 만화 사이트 도메인별로 프록시 경로를 개별 지정합니다.",
  proxyDomainPlaceholder: "도메인 (예: example.com)",
  proxyRuleForceProxy: "항상 프록시",
  proxyRuleForceDirect: "항상 직접 연결",
  proxyRuleCustomProxy: "사용자 프록시",
  proxyAddRule: "규칙 추가",
  proxyRemoveRule: "삭제",
  proxyNoRules: "설정된 도메인 규칙이 없습니다.",

};

const th: Dictionary = {
  brandSubtitle: "ตัวอ่านมังงะเรียบง่าย",
  navHome: "หน้าแรก",
  navHistory: "ประวัติ",
  navSettings: "ตั้งค่า",
  checkUpdates: "เช็กตอนใหม่",
  checking: "กำลังเช็ก...",
  checkingProgress: (d, t) => `กำลังเช็ก (${d}/${t})`,
  checkUpdatesTooltip: "ตรวจสอบตอนใหม่ของมังงะในประวัติการอ่าน",
  lightMode: "โหมดสว่าง",
  darkMode: "โหมดมืด",

  newChapters: "มีตอนใหม่",
  continueReading: "อ่านต่อ",
  viewAllHistory: "ดูประวัติทั้งหมด",
  noRecentTitle: "ยังไม่มีประวัติการอ่าน",

  linkPlaceholder: "วางลิงก์มังงะหรือลิงก์ตอน",
  publicSourceHint: "วางลิงก์การ์ตูนหรือตอนที่เปิดให้อ่านสาธารณะ RtMaga จะค้นหาและโหลดภาพหน้าให้อัตโนมัติ โดยข้ามตอนที่ต้องเข้าสู่ระบบหรือชำระเงิน",
  fetching: "กำลังดึงข้อมูล",
  open: "เปิดอ่าน",
  openVerification: "เปิดหน้าต่างยืนยันตัวตน",
  waitingVerification: "กำลังรอยืนยัน...",
  toastOpeningVerify: "กำลังเปิดหน้าต่างเบราว์เซอร์เพื่อให้คุณยืนยันตัวตน...",
  toastVerifyDone: "ยืนยันเสร็จแล้ว กำลังลองโหลดใหม่อีกครั้ง...",

  badgeNew: "ใหม่",
  chaptersBtn: "ตอน",
  backHome: "หน้าแรก",
  refreshChapters: "รีเฟรชรายการตอน",
  refreshing: "กำลังรีเฟรช...",
  toastChaptersUpdated: "อัปเดตรายการตอนล่าสุดแล้ว",
  chapterCount: (n) => `${n} ตอน`,
  continueChapter: (name) => `อ่านต่อ · ${name}`,
  startReading: "เริ่มอ่าน",
  readFromFirst: "อ่านตั้งแต่ตอนแรก",
  chaptersHeading: "รายการตอน",
  filterChapters: "ค้นหาเลขตอน...",
  newestFirst: "ใหม่สุดก่อน",
  oldestFirst: "เก่าสุดก่อน",

  back: "กลับ",
  backTooltip: "กลับ (Esc)",
  readingFallback: "กำลังอ่าน",
  prevChapterTooltip: "ตอนก่อนหน้า (←)",
  nextChapterTooltip: "ตอนถัดไป (→)",
  quickSettingsTooltip: "ตั้งค่าด่วน",
  fullscreenTooltip: "เต็มหน้าจอ (F)",
  imageWidth: "ความกว้างภาพ",
  fitWindow: "พอดีหน้าต่าง",
  autoAppendNext: "ต่อตอนถัดไปอัตโนมัติ",
  readerBg: "พื้นหลังตัวอ่าน",
  bgDark: "มืด",
  bgLight: "สว่าง",
  bgAppTheme: "ตามแอป",
  loadingPages: "กำลังโหลดภาพในตอน...",
  retry: "ลองใหม่",
  loadingNextChapter: "กำลังโหลดตอนถัดไป...",
  nextChapter: "ตอนถัดไป",
  reachedLatest: "คุณอ่านถึงตอนล่าสุดแล้ว",
  failedPage: (n) => `โหลดหน้าที่ ${n} ไม่สำเร็จ`,
  pageAlt: (n) => `หน้า ${n}`,

  historyTitle: "ประวัติการอ่าน",
  historySubtitle:
    "แอปจะเช็กตอนใหม่ให้อัตโนมัติสำหรับเรื่องในหน้านี้ การลบออกจะหยุดการเช็กตอนใหม่",
  clearAll: "ล้างทั้งหมด",
  confirmClear: "ยืนยันล้างทั้งหมด",
  cancel: "ยกเลิก",
  historyEmptyTitle: "ประวัติว่างเปล่า",
  historyEmptyDesc: "มังงะจะปรากฏที่นี่ทันทีเมื่อคุณเปิดอ่านตอนแรก",
  today: "วันนี้",
  yesterday: "เมื่อวาน",
  earlier: "ก่อนหน้านี้",
  removeHistoryTooltip: "ลบออกจากประวัติ",
  toastRemovedHistory: "ลบออกจากประวัติและหยุดเช็กตอนใหม่แล้ว",
  toastClearedHistory: "ล้างประวัติการอ่านทั้งหมดแล้ว",

  settingsTitle: "ตั้งค่า",
  settingsSubtitle: "การเปลี่ยนแปลงทั้งหมดจะถูกบันทึกและมีผลทันที",
  appearanceSection: "หน้าตาแอป",
  languageLabel: "ภาษา",
  languageDesc: "เลือกภาษาที่แสดงสำหรับเมนู การตั้งค่า และการแจ้งเตือน",
  colorThemeLabel: "ธีมสี",
  colorThemeDesc: "เลือกโหมดสว่าง โหมดมืด หรือตามระบบปฏิบัติการ",
  themeSystem: "ตามระบบ",
  themeLight: "สว่าง",
  themeDark: "มืด",
  readerSection: "ตัวอ่านมังงะ",
  widthModeLabel: "โหมดความกว้างภาพ",
  widthModeDesc: "กำหนดความกว้างเป็นพิกเซล เปอร์เซ็นต์ หรือพอดีหน้าต่าง",
  widthPixels: "พิกเซล",
  widthPercent: "เปอร์เซ็นต์",
  widthLabelPx: (px) => `ความกว้าง (${px} px)`,
  widthLabelPct: (pct) => `ความกว้าง (${pct}%)`,
  gapLabel: (px) => `ระยะห่างระหว่างภาพ (${px} px)`,
  gapDesc: "ตั้งเป็น 0 px เพื่อให้อ่านเลื่อนแนวตั้งแบบไร้รอยต่อ",
  preloadLabel: (n) => `โหลดภาพล่วงหน้า (${n} ภาพ)`,
  preloadDesc: "โหลดภาพด้านล่างไว้ล่วงหน้าเพื่อให้เลื่อนลื่นขึ้น",
  autoAppendDesc: "ปิดหากต้องการแสดงปุ่มกดไปตอนถัดไปแทน",
  updatesSection: "ตรวจหาตอนใหม่",
  checkNow: "เช็กตอนนี้",
  autoCheckLabel: "เช็กประวัติและบุ๊กมาร์กอัตโนมัติ",
  autoCheckDesc: "ทำงานเบื้องหลังตามรอบเวลาที่กำหนด",
  checkIntervalLabel: "รอบเวลาการเช็ก",
  everyHours: (h) => `ทุก ${h} ชั่วโมง`,
  notificationsLabel: "การแจ้งเตือนระบบ",
  notificationsDesc: "แสดงการแจ้งเตือนเมื่อพบตอนใหม่",
  sourcesSection: "แหล่งข้อมูล",
  headlessLabel: "เบราว์เซอร์เบื้องหลัง",
  headlessDesc: "ใช้งานอัตโนมัติบน Windows เมื่อเว็บโหลดภาพด้วย JavaScript",
  cacheSection: "แคชรูปภาพ",
  cacheUsageLabel: "พื้นที่ใช้งานปัจจุบัน",
  cacheUsageDesc: (size, files) => `${size} (${files} ภาพที่แคชไว้)`,
  calculating: "กำลังคำนวณ...",
  clearCache: "ล้างแคช",
  clearing: "กำลังล้าง...",
  maxCacheLabel: (mb) => `ขนาดแคชสูงสุด (${mb} MB)`,
  toastCacheCleared: "ล้างแคชรูปภาพแล้ว",
  toastCacheClearFailed: "ไม่สามารถล้างแคชได้",
  toastSettingsSaveFailed: "บันทึกการตั้งค่าไม่สำเร็จ",
  dismissNotification: "ปิดการแจ้งเตือน",

  toastFoundOne: (title, latest) => `ตอนใหม่: ${title} (${latest})`,
  toastFoundMany: (n) => `มีตอนใหม่สำหรับมังงะ ${n} เรื่อง`,
  toastNoHistoryToCheck: "ยังไม่มีมังงะในประวัติสำหรับตรวจสอบ",
  toastNoNewChapters: (c) => `ตรวจสอบแล้ว ${c} เรื่อง — ยังไม่มีตอนใหม่`,
  toastCheckFailed: "ไม่สามารถเช็กตอนใหม่ได้ในขณะนี้",

  appUpdatesSection: "อัปเดตแอปพลิเคชัน",
  aboutLicenseLabel: "สัญญาอนุญาต",
  aboutCopyright: "ลิขสิทธิ์ (c) 2025-2026 RtMaga (DUXGVEB)",
  aboutNoWarranty: "ซอฟต์แวร์นี้ให้ไว้โดยไม่มีการรับประกันใดๆ ไม่ว่าโดยชัดแจ้งหรือโดยนัย",
  aboutViewLicense: "ดูสัญญาอนุญาต",
  aboutLicenseOpenFailed: "ไม่สามารถเปิดหน้าสัญญาอนุญาตได้",
  appVersionLabel: (v) => `เวอร์ชันปัจจุบัน: v${v}`,
  checkAppUpdatesLabel: "ตรวจสอบเวอร์ชันใหม่อัตโนมัติเมื่อเปิดแอป",
  checkAppUpdatesDesc: "แจ้งเตือนอัตโนมัติเมื่อมี RtMaga เวอร์ชันใหม่",
  checkReleaseNow: "ตรวจหาเวอร์ชันใหม่",
  releaseAvailableBanner: (v) => `มี RtMaga เวอร์ชันใหม่ v${v}`,
  downloadUpdate: "ดาวน์โหลด",
  viewRelease: "ดูรายละเอียด",
  dismissUpdate: "ปิด",
  releaseUpToDate: (v) => `คุณใช้เวอร์ชันล่าสุดอยู่แล้ว (v${v})`,
  releaseCheckFailed: "ไม่สามารถตรวจสอบเวอร์ชันใหม่ได้ในขณะนี้",
  releaseOpenFailed: "ไม่สามารถเปิดลิงก์ดาวน์โหลดได้",
  updatePromptQuestion: "คุณต้องการให้ RtMaga ดาวน์โหลดและติดตั้งอัปเดตนี้โดยอัตโนมัติเลยหรือไม่?",
  updateDataSafeNote:
    "ประวัติการอ่าน ความคืบหน้า รายการมังงะ และการตั้งค่าของคุณจะถูกสำรองและเก็บรักษาไว้ทั้งหมด",
  updateDownloadAndInstall: "ดาวน์โหลดและติดตั้ง",
  updateInstallNow: "ติดตั้งเลย",
  updateLater: "ภายหลัง",
  updateStageDownloading: "กำลังดาวน์โหลดอัปเดต...",
  updateStageVerifying: "กำลังตรวจสอบความถูกต้องของไฟล์...",
  updateStageBackingUp: "กำลังสำรองประวัติและการตั้งค่า...",
  updateStageInstalling: "กำลังเปิดโปรแกรมติดตั้ง...",
  updateStatusRestarting: "เริ่มการติดตั้งแล้ว แอปจะปิดและเปิดใหม่โดยอัตโนมัติหลังอัปเกรด",
  updateAndroidPermissionHint:
    "กรุณาเปิดสิทธิ์ 'ติดตั้งแอปที่ไม่รู้จัก' ให้ RtMaga ในหน้าตั้งค่าที่เปิดขึ้น จากนั้นกลับมาแตะ 'ติดตั้งเลย' (ดาวน์โหลดไฟล์ไว้แล้ว)",
  updateAndroidInstallerOpened:
    "เปิดหน้าติดตั้งของระบบแล้ว ยืนยันการติดตั้งเพื่ออัปเกรดโดยไม่สูญเสียข้อมูล",
  toastHistoryUpdateFailed: "ไม่สามารถอัปเดตประวัติการอ่านได้",

  errInvalidUrlTitle: "ลิงก์ไม่ถูกต้อง",
  errInvalidUrlDetail: "กรุณาวางลิงก์มังงะหรือตอนที่ถูกต้อง (ขึ้นต้นด้วย https://...)",
  errBlockedTitle: (host) => `${host} ต้องการการยืนยันตัวตน`,
  errBlockedDetail:
    "เว็บไซต์เปิดการป้องกันบอท กรุณาเปิดหน้าต่างเบราว์เซอร์เพื่อยืนยันแล้วลองใหม่",
  errNotRecognizedTitle: "ไม่พบข้อมูลมังงะจากลิงก์นี้",
  errNotRecognizedDetail:
    "ลองวางลิงก์หน้าเรื่องหรือตอนโดยตรง หรือเปิดโหมดเบราว์เซอร์เบื้องหลังในการตั้งค่า",
  errNetworkTitle: "ไม่สามารถเชื่อมต่อเว็บไซต์ได้",
  errNotFoundTitle: "ไม่พบข้อมูล",
  errAppTitle: "ข้อผิดพลาดของแอป",
  errGenericTitle: "เกิดข้อผิดพลาด",

  modeVertical: "แนวตั้ง",
  verticalStyleLabel: "รูปแบบแนวตั้ง",
  verticalStyleDesc: "เลือกเลื่อนต่อเนื่องแบบไร้รอยต่อหรือจัดกลุ่มหน้าต่อมุมมอง",
  verticalContinuous: "เลื่อนต่อเนื่อง",
  verticalGrouped: "จัดกลุ่มหน้า",
  snapModeLabel: "การล็อกตำแหน่ง (Snap)",
  snapNone: "อิสระ",
  snapPage: "ทีละหน้า",
  snapGroup: "ทีละกลุ่ม",
  groupSnapLabel: "ล็อกตำแหน่งตามกลุ่ม",
  groupAlignLabel: "การจัดวางกลุ่ม",
  alignCenter: "กึ่งกลาง",
  alignStart: "ด้านบน / จุดเริ่มต้น",
  dimUnfocusedLabel: "ลดแสงหน้านอกโฟกัส",
  dimUnfocusedDesc: "ทำให้หน้าหรือกลุ่มที่อยู่นอกระยะโฟกัสมืดลงเล็กน้อย",
  dimLevelLabel: (pct) => `ระดับความมืด (${pct}%)`,

  proxySection: "พร็อกซีภายในแอป (ข้ามการบล็อก IP)",
  proxySubtitle: "ทำงานเฉพาะใน RtMaga เท่านั้น — ไม่เปลี่ยน VPN ระบบและไม่กระทบแอปอื่น",
  proxyDirect: "เชื่อมต่อตรง",
  proxyEnabled: "ใช้พร็อกซี",
  proxyProtocolLabel: "โปรโตคอล",
  proxyHostLabel: "ที่อยู่พร็อกซี",
  proxyPortLabel: "พอร์ต",
  proxyUsernameLabel: "ชื่อผู้ใช้ (ไม่บังคับ)",
  proxyPasswordLabel: "รหัสผ่าน (ไม่บังคับ)",
  proxyFailClosedLabel: "อนุญาตให้สลับไปเชื่อมต่อตรงเมื่อพร็อกซีล้มเหลว",
  proxyFailClosedDesc: "ปิดไว้เป็นค่าเริ่มต้น (แนะนำ) เพื่อป้องกัน IP จริงรั่วไหลโดยไม่ตั้งใจ",
  proxyTestUrlLabel: "URL ทดสอบ",
  proxyTestBtn: "ทดสอบการเชื่อมต่อ",
  proxyTesting: "กำลังทดสอบ...",
  proxyTestOk: (ms, status) =>
    status ? `เชื่อมต่อผ่านพร็อกซีสำเร็จ (${ms} ms, HTTP ${status})` : `เชื่อมต่อสำเร็จ (${ms} ms)`,
  proxyTestFailed: (msg) => `ทดสอบพร็อกซีไม่สำเร็จ: ${msg}`,
  proxyDomainRulesTitle: "กฎเส้นทางแยกตามโดเมน",
  proxyDomainRulesDesc: "กำหนดการใช้พร็อกซีเฉพาะโดเมนของเว็บมังงะแต่ละแห่ง",
  proxyDomainPlaceholder: "โดเมน (เช่น example.com)",
  proxyRuleForceProxy: "บังคับใช้พร็อกซี",
  proxyRuleForceDirect: "เชื่อมต่อตรงเสมอ",
  proxyRuleCustomProxy: "พร็อกซีเฉพาะ",
  proxyAddRule: "เพิ่มกฎ",
  proxyRemoveRule: "ลบ",
  proxyNoRules: "ยังไม่ได้ตั้งค่ากฎแยกตามโดเมน",

};

interface V3Dictionary {
  navBookmarks: string;
  historyResumeHint: string;
  historyNoResumeTarget: string;
  pressBackAgainToExit: string;

  bookmarksTitle: string;
  bookmarksSubtitle: string;
  bookmarksSortLabel: string;
  bookmarksSortNewest: string;
  bookmarksSortHasNew: string;
  bookmarksSortRecent: string;
  bookmarksSortTitle: string;
  bookmarksEmptyTitle: string;
  bookmarksEmptyDesc: string;
  bookmarkAdd: string;
  bookmarkRemove: string;
  bookmarkedLabel: string;
  toastBookmarkAdded: string;
  toastBookmarkRemoved: string;

  notifCenterTitle: string;
  notifMarkAllRead: string;
  notifEmptyTitle: string;
  notifEmptyDesc: string;
  notifChaptersLabel: (range: string, count: number) => string;
  notifGrantPermissionBtn: string;

  scrollToTopLabel: string;
  orientationAuto: string;
  orientationPortrait: string;
  orientationLandscape: string;

  autoWebtoonLabel: string;
  autoWebtoonDesc: string;
  autoWebtoonBadge: string;
  toastWebtoonDetected: string;
  readerOverrideActive: string;
  readerResetToAuto: string;
  readerOverrideResetToast: string;

  deviceIdentitySection: string;
  deviceDetectedLabel: string;
  deviceCustomNameLabel: string;
  deviceCustomNameDesc: string;
  deviceResetName: string;

  floatingSection: string;
  floatingSubtitle: string;
  floatingScrollTopScreens: string;
  floatingScrollTopPos: string;
  floatingScreenManga: string;
  floatingScreenReader: string;
  floatingReaderSettingsLabel: string;
  floatingReaderSettingsDesc: string;
  floatingOrientationLockLabel: string;
  floatingOrientationLockDesc: string;
  floatingPositionLabel: string;
  floatingEdgeLeft: string;
  floatingEdgeRight: string;
  floatingAutoDimLabel: string;
  floatingAutoDimDesc: string;

  netProtectionSection: string;
  netProtectionSubtitle: string;
  netSystemDns: string;
  netEncryptedDnsOn: string;
  netHonestDisclaimer: string;
  netSelectProvider: string;
  netTypeEncryptedDns: string;
  netTypeDnsFiltering: string;
  netTypeLocalTunnel: string;
  netProfileLabel: string;
  netAccountIdLabel: string;
  netSystemFallbackLabel: string;
  netSystemFallbackDesc: string;
  netTestDnsBtn: string;
  netTestDnsOk: (ms: number, ips: number) => string;
  netTestDnsFailed: string;
  netLocalTunnelPresetBtn: string;
  netLocalTunnelPresetDesc: string;
  netLocalTunnelPresetApplied: string;
  netAdvancedProxyToggle: string;
}

const V3_EN: V3Dictionary = {
  navBookmarks: "Bookmarks",
  historyResumeHint: "Tap History again while on History to resume reading",
  historyNoResumeTarget: "No recent reading session to resume",
  pressBackAgainToExit: "Press Back again to exit",

  bookmarksTitle: "Bookmarks",
  bookmarksSubtitle: "Your saved manga — prioritized first when checking for new chapters.",
  bookmarksSortLabel: "Sort:",
  bookmarksSortNewest: "Recently added",
  bookmarksSortHasNew: "New chapters first",
  bookmarksSortRecent: "Recently read",
  bookmarksSortTitle: "Title (A-Z)",
  bookmarksEmptyTitle: "No bookmarks yet",
  bookmarksEmptyDesc: "Tap the Bookmark button on any manga page or inside the reader to save it here.",
  bookmarkAdd: "Bookmark",
  bookmarkRemove: "Remove bookmark",
  bookmarkedLabel: "Bookmarked",
  toastBookmarkAdded: "Added to Bookmarks",
  toastBookmarkRemoved: "Removed from Bookmarks",

  notifCenterTitle: "Notifications",
  notifMarkAllRead: "Mark all read",
  notifEmptyTitle: "All caught up",
  notifEmptyDesc: "New chapter alerts for your bookmarks and reading history will appear here.",
  notifChaptersLabel: (range, count) =>
    count > 1 ? `New chapters ${range} (+${count})` : `New: ${range}`,
  notifGrantPermissionBtn: "Allow notifications",

  scrollToTopLabel: "Scroll to top",
  orientationAuto: "Orientation: Auto",
  orientationPortrait: "Locked: Portrait",
  orientationLandscape: "Locked: Landscape",

  autoWebtoonLabel: "Auto Webtoon / Long-Strip detection",
  autoWebtoonDesc: "Passively detects tall webtoon strips from loaded pages and switches to seamless vertical scrolling.",
  autoWebtoonBadge: "Auto Webtoon mode",
  toastWebtoonDetected: "Webtoon format detected — switched to seamless vertical strip",
  readerOverrideActive: "Custom mode for this manga",
  readerResetToAuto: "Reset to Auto",
  readerOverrideResetToast: "Reset to automatic reading mode",

  deviceIdentitySection: "Device Identity",
  deviceDetectedLabel: "Detected device",
  deviceCustomNameLabel: "Display name",
  deviceCustomNameDesc: "Leave empty to use your real device name automatically.",
  deviceResetName: "Reset to detected name",

  floatingSection: "Floating Controls",
  floatingSubtitle: "Customize floating button visibility and screen placement (auto-avoids overlaps and cutouts).",
  floatingScrollTopScreens: "Show Scroll-to-Top button on",
  floatingScrollTopPos: "Scroll-to-Top placement",
  floatingScreenManga: "Manga",
  floatingScreenReader: "Reader",
  floatingReaderSettingsLabel: "Floating Reader Settings button",
  floatingReaderSettingsDesc: "Quick-access button inside the reader to adjust layout and mode.",
  floatingOrientationLockLabel: "Mobile Orientation Lock button",
  floatingOrientationLockDesc: "Quickly lock Portrait, Landscape, or Auto rotation while reading on mobile.",
  floatingPositionLabel: "Edge & vertical height",
  floatingEdgeLeft: "Left",
  floatingEdgeRight: "Right",
  floatingAutoDimLabel: "Auto-dim floating controls in Reader",
  floatingAutoDimDesc: "Gently fades floating buttons when idle and restores brightness on touch.",

  netProtectionSection: "Network Protection (In-App DNS)",
  netProtectionSubtitle: "Encrypted DNS (DoH) for manga requests inside RtMaga — no system VPN required.",
  netSystemDns: "System DNS",
  netEncryptedDnsOn: "Encrypted DNS",
  netHonestDisclaimer:
    "Encrypted DNS / DNS Filtering encrypts domain lookups inside RtMaga to bypass ISP DNS blocking or filter ad/malware domains. It is NOT a VPN and does not hide your IP address; for full IP tunneling, use a local SOCKS5/HTTP proxy or external VPN.",
  netSelectProvider: "Choose a provider",
  netTypeEncryptedDns: "Encrypted DNS",
  netTypeDnsFiltering: "DNS Filtering",
  netTypeLocalTunnel: "Local Tunnel",
  netProfileLabel: "Filtering profile",
  netAccountIdLabel: "Profile / Account ID",
  netSystemFallbackLabel: "Switch to System DNS on failure",
  netSystemFallbackDesc: "Automatically use OS DNS if the selected provider cannot be reached.",
  netTestDnsBtn: "Test DNS provider",
  netTestDnsOk: (ms, ips) => `Connected · ${ms} ms (${ips} IPs)`,
  netTestDnsFailed: "Connection failed",
  netLocalTunnelPresetBtn: "Use Local SOCKS5 Tunnel (127.0.0.1:40000)",
  netLocalTunnelPresetDesc: "Route RtMaga traffic through a local SOCKS5 proxy tunnel (e.g. local WARP proxy).",
  netLocalTunnelPresetApplied: "Applied local SOCKS5 tunnel preset (127.0.0.1:40000)",
  netAdvancedProxyToggle: "Advanced Proxy & Per-Domain Rules",
};

const V3_VI: V3Dictionary = {
  navBookmarks: "Đánh dấu",
  historyResumeHint: "Nhấn Lịch sử lần nữa khi đang ở trang Lịch sử để đọc tiếp ngay",
  historyNoResumeTarget: "Chưa có truyện gần đây để đọc tiếp",
  pressBackAgainToExit: "Nhấn Quay lại lần nữa để thoát",

  bookmarksTitle: "Truyện đã đánh dấu",
  bookmarksSubtitle: "Danh sách yêu thích — được ưu tiên kiểm tra chương mới trước.",
  bookmarksSortLabel: "Sắp xếp:",
  bookmarksSortNewest: "Mới thêm",
  bookmarksSortHasNew: "Có chương mới",
  bookmarksSortRecent: "Đọc gần đây",
  bookmarksSortTitle: "Tên truyện (A-Z)",
  bookmarksEmptyTitle: "Chưa có truyện nào được đánh dấu",
  bookmarksEmptyDesc: "Nhấn nút Đánh dấu trên trang chi tiết truyện hoặc trong trình đọc để lưu lại đây.",
  bookmarkAdd: "Đánh dấu",
  bookmarkRemove: "Bỏ đánh dấu",
  bookmarkedLabel: "Đã đánh dấu",
  toastBookmarkAdded: "Đã thêm vào Đánh dấu",
  toastBookmarkRemoved: "Đã bỏ khỏi Đánh dấu",

  notifCenterTitle: "Thông báo",
  notifMarkAllRead: "Đọc tất cả",
  notifEmptyTitle: "Chưa có thông báo mới",
  notifEmptyDesc: "Thông báo chương mới từ truyện đánh dấu và lịch sử đọc sẽ hiển thị tại đây.",
  notifChaptersLabel: (range, count) =>
    count > 1 ? `Chương mới ${range} (+${count})` : `Mới: ${range}`,
  notifGrantPermissionBtn: "Cấp quyền thông báo",

  scrollToTopLabel: "Lên đầu trang",
  orientationAuto: "Xoay màn hình: Tự động",
  orientationPortrait: "Khóa dọc",
  orientationLandscape: "Khóa ngang",

  autoWebtoonLabel: "Tự động nhận diện Webtoon / Dải dài",
  autoWebtoonDesc: "Phân tích tỷ lệ ảnh đã tải và tự chuyển sang cuộn dọc liền mạch không khoảng trống.",
  autoWebtoonBadge: "Chế độ Webtoon tự động",
  toastWebtoonDetected: "Phát hiện truyện Webtoon — tự chuyển sang cuộn dọc liền mạch",
  readerOverrideActive: "Chế độ riêng cho truyện này",
  readerResetToAuto: "Về tự động",
  readerOverrideResetToast: "Đã đặt lại chế độ đọc tự động",

  deviceIdentitySection: "Tên thiết bị",
  deviceDetectedLabel: "Thiết bị được nhận diện",
  deviceCustomNameLabel: "Tên hiển thị",
  deviceCustomNameDesc: "Để trống để tự dùng tên thật của thiết bị.",
  deviceResetName: "Khôi phục tên mặc định",

  floatingSection: "Nút nổi tùy chỉnh",
  floatingSubtitle: "Tùy chỉnh hiển thị và vị trí các nút nổi (tự động tránh chồng lấn và vùng khuyết màn hình).",
  floatingScrollTopScreens: "Hiện nút Lên đầu trang tại",
  floatingScrollTopPos: "Vị trí nút Lên đầu trang",
  floatingScreenManga: "Chi tiết truyện",
  floatingScreenReader: "Trình đọc",
  floatingReaderSettingsLabel: "Nút Cài đặt đọc nổi",
  floatingReaderSettingsDesc: "Nút mở nhanh cài đặt chế độ đọc ngay trong trình đọc.",
  floatingOrientationLockLabel: "Nút Khóa xoay màn hình (Di động)",
  floatingOrientationLockDesc: "Chuyển nhanh giữa Tự động, Khóa dọc và Khóa ngang khi đọc trên điện thoại.",
  floatingPositionLabel: "Cạnh & độ cao dọc",
  floatingEdgeLeft: "Trái",
  floatingEdgeRight: "Phải",
  floatingAutoDimLabel: "Tự làm mờ nút nổi khi đang đọc",
  floatingAutoDimDesc: "Tự giảm độ sáng nút nổi khi không thao tác và sáng lại khi chạm.",

  netProtectionSection: "Bảo vệ mạng (DNS nội bộ)",
  netProtectionSubtitle: "Chọn nhanh nhà cung cấp DNS mã hóa (DoH) trong ứng dụng — không cần cấu hình phức tạp hay VPN hệ thống.",
  netSystemDns: "DNS hệ thống",
  netEncryptedDnsOn: "Bật DNS mã hóa",
  netHonestDisclaimer:
    "DNS mã hóa / Lọc DNS chỉ mã hóa tra cứu tên miền bên trong RtMaga để vượt chặn DNS nhà mạng hoặc lọc quảng cáo/mã độc. Đây KHÔNG phải VPN và không ẩn địa chỉ IP; nếu cần định tuyến toàn bộ lưu lượng, hãy dùng đường hầm SOCKS5/HTTP cục bộ hoặc VPN ngoài.",
  netSelectProvider: "Chọn nhà cung cấp",
  netTypeEncryptedDns: "DNS mã hóa",
  netTypeDnsFiltering: "Lọc DNS",
  netTypeLocalTunnel: "Đường hầm cục bộ",
  netProfileLabel: "Hồ sơ lọc",
  netAccountIdLabel: "Mã hồ sơ / Tài khoản",
  netSystemFallbackLabel: "Tự về DNS hệ thống khi lỗi",
  netSystemFallbackDesc: "Tự chuyển về DNS mặc định của máy nếu không kết nối được máy chủ DNS đã chọn.",
  netTestDnsBtn: "Kiểm tra DNS",
  netTestDnsOk: (ms, ips) => `Đã kết nối · ${ms} ms (${ips} IP)`,
  netTestDnsFailed: "Kết nối thất bại",
  netLocalTunnelPresetBtn: "Dùng đường hầm SOCKS5 cục bộ (127.0.0.1:40000)",
  netLocalTunnelPresetDesc: "Định tuyến lưu lượng qua đường hầm SOCKS5 cục bộ (ví dụ dịch vụ WARP cục bộ).",
  netLocalTunnelPresetApplied: "Đã áp dụng cấu hình đường hầm SOCKS5 cục bộ (127.0.0.1:40000)",
  netAdvancedProxyToggle: "Cấu hình máy chủ trung gian nâng cao & Quy tắc theo tên miền",
};

const V3_ZH: V3Dictionary = {
  ...V3_EN,
  navBookmarks: "收藏",
  historyResumeHint: "在历史页面再次点击“历史”可立即继续上次阅读",
  historyNoResumeTarget: "暂无可继续的阅读记录",
  pressBackAgainToExit: "再按一次返回退出",
  bookmarksTitle: "我的收藏",
  bookmarksSubtitle: "优先检查新章节。",
  bookmarksSortLabel: "排序：",
  bookmarksSortNewest: "最近添加",
  bookmarksSortHasNew: "有新章节优先",
  bookmarksSortRecent: "最近阅读",
  bookmarksSortTitle: "按标题 (A-Z)",
  bookmarksEmptyTitle: "暂无收藏",
  bookmarksEmptyDesc: "在漫画详情页或阅读器中点击收藏按钮即可添加到这里。",
  bookmarkAdd: "收藏",
  bookmarkRemove: "取消收藏",
  bookmarkedLabel: "已收藏",
  toastBookmarkAdded: "已加入收藏",
  toastBookmarkRemoved: "已取消收藏",
  notifCenterTitle: "通知中心",
  notifMarkAllRead: "全部已读",
  notifEmptyTitle: "暂无新通知",
  notifEmptyDesc: "收藏和阅读历史的新章节更新提醒将显示在这里。",
  notifChaptersLabel: (range, count) => (count > 1 ? `新章节 ${range} (+${count})` : `新：${range}`),
  notifGrantPermissionBtn: "允许通知",
  scrollToTopLabel: "回到顶部",
  orientationAuto: "方向：自动",
  orientationPortrait: "锁定竖屏",
  orientationLandscape: "锁定横屏",
  autoWebtoonLabel: "自动识别条漫 (Webtoon)",
  autoWebtoonDesc: "根据已加载图片的长宽比自动切换为无缝长图垂直滚动。",
  autoWebtoonBadge: "自动条漫模式",
  toastWebtoonDetected: "检测到条漫格式 — 已切换为无缝竖向模式",
  readerOverrideActive: "此漫画已手动指定模式",
  readerResetToAuto: "恢复自动",
  readerOverrideResetToast: "已恢复自动阅读模式",
  deviceIdentitySection: "设备名称",
  deviceDetectedLabel: "检测到的设备",
  deviceCustomNameLabel: "自定义名称",
  deviceCustomNameDesc: "留空则自动使用真实设备名称。",
  deviceResetName: "恢复默认名称",
  floatingSection: "悬浮按钮设置",
  floatingSubtitle: "自定义悬浮按钮显示页面与位置（自动避让重叠与刘海区域）。",
  floatingScrollTopScreens: "在以下页面显示回到顶部按钮",
  floatingScrollTopPos: "回到顶部按钮位置",
  floatingScreenManga: "漫画详情",
  floatingScreenReader: "阅读器",
  floatingReaderSettingsLabel: "阅读器悬浮设置按钮",
  floatingReaderSettingsDesc: "在阅读器中快速打开阅读设置。",
  floatingOrientationLockLabel: "移动端方向锁定按钮",
  floatingOrientationLockDesc: "快速切换自动/竖屏/横屏锁定。",
  floatingPositionLabel: "边缘与垂直位置",
  floatingEdgeLeft: "左侧",
  floatingEdgeRight: "右侧",
  floatingAutoDimLabel: "阅读时闲置自动淡化",
  floatingAutoDimDesc: "无操作时自动降低悬浮按钮透明度，触摸时恢复。",
  netProtectionSection: "网络保护（应用内加密 DNS）",
  netProtectionSubtitle: "内置免配置 DNS-over-HTTPS 服务商，无需系统 VPN。",
  netSystemDns: "系统 DNS",
  netEncryptedDnsOn: "启用加密 DNS",
  netSelectProvider: "选择服务商",
  netTypeEncryptedDns: "加密 DNS",
  netTypeDnsFiltering: "DNS 过滤",
  netTypeLocalTunnel: "本地隧道",
  netProfileLabel: "过滤配置",
  netTestDnsBtn: "测试 DNS 连接",
  netTestDnsOk: (ms, ips) => `已连接 · ${ms} ms (${ips} 个 IP)`,
  netTestDnsFailed: "连接失败",
  netAdvancedProxyToggle: "高级代理与按域名规则",
};

const V3_JA: V3Dictionary = {
  ...V3_EN,
  navBookmarks: "ブックマーク",
  historyResumeHint: "履歴画面でもう一度「履歴」を押すと前回の続きから開きます",
  historyNoResumeTarget: "再開できる閲覧履歴がありません",
  pressBackAgainToExit: "もう一度戻ると終了します",
  bookmarksTitle: "ブックマーク",
  bookmarksSubtitle: "新着チェックで優先されます。",
  bookmarksSortLabel: "並び替え：",
  bookmarksSortNewest: "追加順",
  bookmarksSortHasNew: "新着優先",
  bookmarksSortRecent: "最近読んだ順",
  bookmarksSortTitle: "タイトル順",
  bookmarksEmptyTitle: "ブックマークはありません",
  bookmarksEmptyDesc: "作品ページやリーダーのブックマークボタンから追加できます。",
  bookmarkAdd: "ブックマーク",
  bookmarkRemove: "ブックマーク解除",
  bookmarkedLabel: "登録済み",
  toastBookmarkAdded: "ブックマークに追加しました",
  toastBookmarkRemoved: "ブックマークを解除しました",
  notifCenterTitle: "通知センター",
  notifMarkAllRead: "すべて既読",
  notifEmptyTitle: "新しい通知はありません",
  notifEmptyDesc: "新着チャプターの通知がここに表示されます。",
  notifChaptersLabel: (range, count) => (count > 1 ? `新着 ${range} (+${count})` : `新着: ${range}`),
  notifGrantPermissionBtn: "通知を許可",
  scrollToTopLabel: "トップへ戻る",
  orientationAuto: "回転: 自動",
  orientationPortrait: "縦向き固定",
  orientationLandscape: "横向き固定",
  autoWebtoonLabel: "Webtoon / 縦読み自動判定",
  autoWebtoonDesc: "縦長画像を自動検出し、シームレスな縦スクロールに切り替えます。",
  autoWebtoonBadge: "自動Webtoonモード",
  toastWebtoonDetected: "Webtoon形式を検出 — 縦読みモードに切替しました",
  readerOverrideActive: "この作品のカスタムモード",
  readerResetToAuto: "自動に戻す",
  readerOverrideResetToast: "自動モードにリセットしました",
  deviceIdentitySection: "デバイス名",
  deviceDetectedLabel: "検出されたデバイス",
  deviceCustomNameLabel: "表示名",
  deviceCustomNameDesc: "空欄の場合は実際のデバイス名を使用します。",
  floatingSection: "フローティングボタン",
  floatingSubtitle: "画面ごとの表示切替と配置位置を調整できます。",
  floatingScrollTopScreens: "トップへ戻るボタンの表示画面",
  floatingEdgeLeft: "左",
  floatingEdgeRight: "右",
  netProtectionSection: "ネットワーク保護 (アプリ内DNS)",
  netSystemDns: "システムDNS",
  netEncryptedDnsOn: "暗号化DNS",
  netTestDnsBtn: "DNS接続テスト",
  netAdvancedProxyToggle: "詳細プロキシ設定とドメインルール",
};

const V3_RU: V3Dictionary = {
  ...V3_EN,
  navBookmarks: "Закладки",
  historyResumeHint: "Нажмите «История» ещё раз, чтобы продолжить чтение",
  historyNoResumeTarget: "Нет недавней главы для продолжения",
  pressBackAgainToExit: "Нажмите «Назад» ещё раз для выхода",
  bookmarksTitle: "Закладки",
  bookmarksSubtitle: "Проверяются первыми на новые главы.",
  bookmarksSortLabel: "Сортировка:",
  bookmarksSortNewest: "Недавние",
  bookmarksSortHasNew: "С новыми главами",
  bookmarksSortRecent: "Недавно прочитанные",
  bookmarksSortTitle: "По названию",
  bookmarksEmptyTitle: "Закладок пока нет",
  bookmarksEmptyDesc: "Нажмите кнопку закладки на странице манги или в читалке.",
  bookmarkAdd: "В закладки",
  bookmarkRemove: "Убрать закладку",
  bookmarkedLabel: "В закладках",
  toastBookmarkAdded: "Добавлено в закладки",
  toastBookmarkRemoved: "Удалено из закладок",
  notifCenterTitle: "Уведомления",
  notifMarkAllRead: "Прочитать все",
  notifEmptyTitle: "Нет новых уведомлений",
  notifEmptyDesc: "Здесь появятся уведомления о новых главах.",
  notifGrantPermissionBtn: "Разрешить уведомления",
  scrollToTopLabel: "Наверх",
  orientationAuto: "Ориентация: Авто",
  orientationPortrait: "Портретная",
  orientationLandscape: "Альбомная",
  deviceIdentitySection: "Имя устройства",
  floatingSection: "Плавающие кнопки",
  floatingEdgeLeft: "Слева",
  floatingEdgeRight: "Справа",
  netProtectionSection: "Защита сети (Encrypted DNS)",
  netSystemDns: "Системный DNS",
  netEncryptedDnsOn: "Шифрованный DNS",
  netTestDnsBtn: "Проверить DNS",
  netAdvancedProxyToggle: "Расширенный прокси и правила доменов",
};

const V3_KO: V3Dictionary = {
  ...V3_EN,
  navBookmarks: "북마크",
  historyResumeHint: "기록 화면에서 기록을 다시 누르면 마지막으로 보던 화를 이어서 봅니다",
  historyNoResumeTarget: "이어서 볼 최근 기록이 없습니다",
  pressBackAgainToExit: "한 번 더 뒤로 누르면 종료됩니다",
  bookmarksTitle: "북마크",
  bookmarksSubtitle: "새 챕터 확인 시 우선 체크됩니다.",
  bookmarksSortLabel: "정렬:",
  bookmarksSortNewest: "최근 추가순",
  bookmarksSortHasNew: "새 챕터 우선",
  bookmarksSortRecent: "최근 읽은순",
  bookmarksSortTitle: "제목순",
  bookmarksEmptyTitle: "북마크가 없습니다",
  bookmarksEmptyDesc: "만화 정보 페이지나 뷰어에서 북마크 버튼을 눌러 저장하세요.",
  bookmarkAdd: "북마크",
  bookmarkRemove: "북마크 해제",
  bookmarkedLabel: "북마크됨",
  toastBookmarkAdded: "북마크에 추가됨",
  toastBookmarkRemoved: "북마크에서 제거됨",
  notifCenterTitle: "알림 센터",
  notifMarkAllRead: "모두 읽음",
  notifEmptyTitle: "새 알림이 없습니다",
  notifEmptyDesc: "새 챕터 알림이 여기에 표시됩니다.",
  notifGrantPermissionBtn: "알림 허용",
  scrollToTopLabel: "맨 위로",
  orientationAuto: "회전: 자동",
  orientationPortrait: "세로 고정",
  orientationLandscape: "가로 고정",
  deviceIdentitySection: "기기 이름",
  floatingSection: "플로팅 버튼",
  floatingEdgeLeft: "왼쪽",
  floatingEdgeRight: "오른쪽",
  netProtectionSection: "네트워크 보호 (앱 내 암호화 DNS)",
  netSystemDns: "시스템 DNS",
  netEncryptedDnsOn: "암호화 DNS",
  netTestDnsBtn: "DNS 연결 테스트",
  netAdvancedProxyToggle: "고급 프록시 및 도메인 규칙",
};

const V3_TH: V3Dictionary = {
  ...V3_EN,
  navBookmarks: "บุ๊กมาร์ก",
  historyResumeHint: "กดประวัติอีกครั้งขณะอยู่ในหน้าประวัติเพื่ออ่านต่อทันที",
  historyNoResumeTarget: "ยังไม่มีประวัติการอ่านล่าสุด",
  pressBackAgainToExit: "กดย้อนกลับอีกครั้งเพื่อออก",
  bookmarksTitle: "บุ๊กมาร์ก",
  bookmarksSubtitle: "ตรวจสอบตอนใหม่ก่อนเป็นอันดับแรก",
  bookmarksSortLabel: "เรียงตาม:",
  bookmarksSortNewest: "เพิ่มล่าสุด",
  bookmarksSortHasNew: "มีตอนใหม่ก่อน",
  bookmarksSortRecent: "อ่านล่าสุด",
  bookmarksSortTitle: "ชื่อเรื่อง (A-Z)",
  bookmarksEmptyTitle: "ยังไม่มีบุ๊กมาร์ก",
  bookmarksEmptyDesc: "กดปุ่มบุ๊กมาร์กในหน้ามังงะหรือหน้าอ่านเพื่อบันทึกไว้ที่นี่",
  bookmarkAdd: "บุ๊กมาร์ก",
  bookmarkRemove: "ลบบุ๊กมาร์ก",
  bookmarkedLabel: "บุ๊กมาร์กแล้ว",
  toastBookmarkAdded: "เพิ่มในบุ๊กมาร์กแล้ว",
  toastBookmarkRemoved: "ลบออกจากบุ๊กมาร์กแล้ว",
  notifCenterTitle: "การแจ้งเตือน",
  notifMarkAllRead: "อ่านทั้งหมด",
  notifEmptyTitle: "ไม่มีการแจ้งเตือนใหม่",
  notifEmptyDesc: "การแจ้งเตือนตอนใหม่จะปรากฏที่นี่",
  notifGrantPermissionBtn: "อนุญาตการแจ้งเตือน",
  scrollToTopLabel: "เลื่อนขึ้นด้านบน",
  orientationAuto: "การหมุน: อัตโนมัติ",
  orientationPortrait: "ล็อกแนวตั้ง",
  orientationLandscape: "ล็อกแนวนอน",
  deviceIdentitySection: "ชื่ออุปกรณ์",
  floatingSection: "ปุ่มลอยแบบกำหนดเอง",
  floatingEdgeLeft: "ซ้าย",
  floatingEdgeRight: "ขวา",
  netProtectionSection: "การป้องกันเครือข่าย (DNS ภายในแอป)",
  netSystemDns: "DNS ของระบบ",
  netEncryptedDnsOn: "DNS เข้ารหัส",
  netTestDnsBtn: "ทดสอบ DNS",
  netAdvancedProxyToggle: "พร็อกซีขั้นสูงและกฎตามโดเมน",
};

const V3_DICTIONARIES: Record<Language, V3Dictionary> = {
  en: V3_EN,
  vi: V3_VI,
  zh: V3_ZH,
  ja: V3_JA,
  ru: V3_RU,
  ko: V3_KO,
  th: V3_TH,
};

export interface V4Dictionary {
  errUnsupportedSourceTitle: (host: string) => string;
  errTimeoutTitle: string;
  errHttpStatusTitle: (status: number) => string;
  errMissingImagesTitle: string;
  errInvalidImageTitle: string;
  errCorruptedDataTitle: string;

  toastSectionReset: string;
  toastAllSettingsReset: string;

  failedPageSkipped: (n: number) => string;
  retryingPage: (n: number, attempt: number) => string;
  readerResetZoom: string;
  quickChapterJump: string;
  noGapModeLabel: string;
  noGapModeDesc: string;
  keepScreenOnLabel: string;
  keepScreenOnDesc: string;
  skipBrokenImagesLabel: string;
  skipBrokenImagesDesc: string;
  chapterDividerFinished: (name: string) => string;
  readerProgressSeek: string;

  badgeCompleted: string;
  unreadBadge: (n: number) => string;
  coverTapResumeHint: string;
  toastMangaCompletedNoResume: string;
  crashRecoveryTitle: string;
  crashRecoveryDesc: (title: string, chapter: string) => string;
  crashRecoveryResume: string;
  completedSection: string;
  completedSectionDesc: string;

  quickJumpPlaceholder: string;
  quickJumpGo: string;
  quickJumpNotFound: (query: string) => string;
  hideMangaBtn: string;
  hideMangaDesc: string;
  toastMangaHidden: string;
  deleteMangaBtn: string;
  deleteMangaConfirmTitle: string;
  deleteMangaConfirmScope: (title: string) => string;
  deleteMangaConfirmBtn: string;
  toastMangaDeleted: string;

  visualPreviewTitle: string;
  previewGapChip: string;
  previewMarginChip: string;

  diagnosticsSection: string;
  diagnosticsDesc: string;
  diagnosticsCount: (n: number) => string;
  diagnosticsRefreshBtn: string;
  diagnosticsCopyBtn: string;
  diagnosticsExportBtn: string;
  diagnosticsClearBtn: string;
  diagnosticsEmpty: string;
  diagnosticsCopied: string;
  diagnosticsExported: string;
  diagnosticsCleared: string;
  diagnosticsExportFailed: string;

  settingsSearchClear: string;
  settingsSearchEmpty: (query: string) => string;
  resetSectionBtn: string;
  verticalMarginLabel: (px: number) => string;
  verticalMarginDesc: string;
  dimLevelDesc: string;
  pageGapDesc: string;
  snapModeDesc: string;
  doubleTapActionLabel: string;
  doubleTapActionDesc: string;
  doubleTapZoom: string;
  doubleTapToggleToolbar: string;
  doubleTapNextPage: string;
  doubleTapDisabled: string;
  toolbarAutoHideLabel: string;
  toolbarAutoHideDesc: string;
  toolbarAutoHideOff: string;
  secondsOption: (sec: number) => string;
  autoMarkReadLabel: string;
  autoMarkReadDesc: string;
  readerBgDesc: string;
  checkIntervalDesc: string;
  speedLimitLabel: string;
  speedLimitDesc: string;
  speedLimitUnlimited: string;
  cachePreservesUserDataNote: string;
  maxCacheDesc: string;
  cacheBySourceTitle: string;
  cacheBySourceDesc: string;
  cacheByMangaTitle: string;
  cacheByMangaDesc: string;
  toastScopedCacheCleared: (target: string) => string;
  hiddenMangaSection: string;
  hiddenMangaDesc: string;
  hiddenMangaEmpty: string;
  unhideMangaBtn: string;
  toastMangaUnhidden: (title: string) => string;
  resetAllSection: string;
  resetAllDesc: string;
  resetAllBtn: string;
  resetAllConfirmTitle: string;
  resetAllConfirmDesc: string;
  resetSectionConfirmDesc: (section: string) => string;

  netSystemDnsActiveNote: string;
  netMissingAccountIdWarn: string;
  readerCatLayout: string;
  readerCatDisplay: string;
  readerCatControls: string;
  readerCatBehavior: string;
  openFullSettingsBtn: string;
  longPressConfigHint: string;
  scrollTopQuickConfigTitle: string;
  orientationQuickConfigTitle: string;
  orientationCurrentMode: string;
  buttonVisibilityLabel: string;
  noGapWebtoonHint: string;
}

const V4_EN: V4Dictionary = {
  errUnsupportedSourceTitle: (host) => `Unsupported source (${host})`,
  errTimeoutTitle: "Request timed out",
  errHttpStatusTitle: (status) => `Website returned HTTP ${status}`,
  errMissingImagesTitle: "No readable images found",
  errInvalidImageTitle: "Invalid or unsupported image format",
  errCorruptedDataTitle: "Corrupted or unreadable data",

  toastSectionReset: "Section restored to default settings.",
  toastAllSettingsReset: "All settings restored to defaults. Your library and history were preserved.",

  failedPageSkipped: (n) => `Page ${n} failed (skipped)`,
  retryingPage: (n, attempt) => `Retrying page ${n} (attempt ${attempt})...`,
  readerResetZoom: "Reset zoom",
  quickChapterJump: "Quick chapter jump",
  noGapModeLabel: "No-Gap mode",
  noGapModeDesc: "Remove all vertical spacing between pages for seamless long-strip reading.",
  keepScreenOnLabel: "Keep screen on while reading",
  keepScreenOnDesc: "Prevent the display from sleeping while the reader is active.",
  skipBrokenImagesLabel: "Skip broken images",
  skipBrokenImagesDesc: "Collapse permanently failed pages into a compact inline retry pill.",
  chapterDividerFinished: (name) => `End of ${name}`,
  readerProgressSeek: "Seek reading position",

  badgeCompleted: "Completed",
  unreadBadge: (n) => `${n} unread`,
  coverTapResumeHint: "Tap cover to resume reading",
  toastMangaCompletedNoResume: "You have finished all available chapters. Tap the title to browse chapters.",
  crashRecoveryTitle: "Previous reading session ended unexpectedly",
  crashRecoveryDesc: (title, chapter) => `Resume ${title} — ${chapter}?`,
  crashRecoveryResume: "Resume session",
  completedSection: "Completed",
  completedSectionDesc: "Manga you have caught up on. They automatically return above when a new chapter is detected.",

  quickJumpPlaceholder: "Jump to chapter #...",
  quickJumpGo: "Go",
  quickJumpNotFound: (q) => `No chapter matching "${q}".`,
  hideMangaBtn: "Hide",
  hideMangaDesc: "Hide this manga from Home, History, and Bookmarks without deleting its data.",
  toastMangaHidden: "Manga hidden. You can restore it anytime in Settings > Hidden Manga.",
  deleteMangaBtn: "Delete",
  deleteMangaConfirmTitle: "Delete manga permanently?",
  deleteMangaConfirmScope: (title) =>
    `This will permanently delete "${title}" along with its chapters, reading history, bookmarks, notifications, and cached page images. This cannot be undone.`,
  deleteMangaConfirmBtn: "Delete permanently",
  toastMangaDeleted: "Manga and all associated local data were permanently deleted.",

  visualPreviewTitle: "Live Layout Preview",
  previewGapChip: "Gap",
  previewMarginChip: "Margin",

  diagnosticsSection: "Crash & Error Diagnostics",
  diagnosticsDesc: "Recent local application errors and crash reports (credentials and sensitive details are automatically hidden).",
  diagnosticsCount: (n) => (n === 1 ? "1 log entry" : `${n} log entries`),
  diagnosticsRefreshBtn: "Refresh",
  diagnosticsCopyBtn: "Copy JSON",
  diagnosticsExportBtn: "Export Logs",
  diagnosticsClearBtn: "Clear",
  diagnosticsEmpty: "No error or crash logs recorded.",
  diagnosticsCopied: "Diagnostic logs copied to clipboard (sensitive data hidden).",
  diagnosticsExported: "Diagnostic logs exported (sensitive data hidden).",
  diagnosticsCleared: "Diagnostic logs cleared.",
  diagnosticsExportFailed: "Could not export diagnostic logs.",

  settingsSearchClear: "Clear search",
  settingsSearchEmpty: (q) => `No settings match "${q}".`,
  resetSectionBtn: "Reset",
  verticalMarginLabel: (px) => `Vertical side margin (${px} px)`,
  verticalMarginDesc: "Add breathing room on the left and right edges in vertical reading mode.",
  dimLevelDesc: "Adjust how strongly non-focused pages are dimmed.",
  pageGapDesc: "Spacing between individual pages inside a spread group.",
  snapModeDesc: "Automatically snap scrolling to individual pages, groups, or scroll freely.",
  doubleTapActionLabel: "Double-tap action",
  doubleTapActionDesc: "Choose what happens when you double-tap inside the reader.",
  doubleTapZoom: "Zoom (1x ↔ 1.8x)",
  doubleTapToggleToolbar: "Toggle toolbar",
  doubleTapNextPage: "Next page / scroll down",
  doubleTapDisabled: "Disabled",
  toolbarAutoHideLabel: "Toolbar auto-hide delay",
  toolbarAutoHideDesc: "Automatically hide reader controls after a period of inactivity.",
  toolbarAutoHideOff: "Off (manual only)",
  secondsOption: (sec) => `${sec} seconds`,
  autoMarkReadLabel: "Auto-mark chapter read on open",
  autoMarkReadDesc: "Immediately mark a chapter as read as soon as you open it in the reader.",
  readerBgDesc: "Choose a dark, light, or app-matched backdrop behind manga pages.",
  checkIntervalDesc: "How frequently background update checks run while the app is open.",
  speedLimitLabel: "Global network speed limit",
  speedLimitDesc: "Throttle total download bandwidth across chapters and images (0 = Unlimited).",
  speedLimitUnlimited: "Unlimited",
  cachePreservesUserDataNote: "Clearing cache only removes temporary images — your library, history, bookmarks, and settings stay safe.",
  maxCacheDesc: "Oldest cached images are automatically removed when disk usage exceeds this limit.",
  cacheBySourceTitle: "Clear cache by source",
  cacheBySourceDesc: "Remove cached images belonging to a single website.",
  cacheByMangaTitle: "Clear cache by manga",
  cacheByMangaDesc: "Remove cached images for a specific manga title.",
  toastScopedCacheCleared: (target) => `Cleared cached images for ${target}.`,
  hiddenMangaSection: "Hidden Manga",
  hiddenMangaDesc: "Manage manga hidden from Home, History, and Bookmarks. Unhide to restore or delete permanently.",
  hiddenMangaEmpty: "No hidden manga.",
  unhideMangaBtn: "Unhide",
  toastMangaUnhidden: (title) => `Restored "${title}" to your library.`,
  resetAllSection: "Reset All Settings",
  resetAllDesc: "Restore every preference back to factory defaults without deleting your manga, history, bookmarks, or cache.",
  resetAllBtn: "Reset all settings",
  resetAllConfirmTitle: "Reset all settings to defaults?",
  resetAllConfirmDesc:
    "All appearance, reader, floating controls, network, and source preferences will be reset to defaults. Your manga library, chapters, reading history, bookmarks, and image cache will NOT be deleted.",
  resetSectionConfirmDesc: (section) => `Restore "${section}" settings to defaults?`,

  netSystemDnsActiveNote:
    "System DNS is active — custom encrypted DNS is disabled. Switch to Encrypted DNS to choose a provider.",
  netMissingAccountIdWarn:
    "Enter your Profile ID above before enabling this provider, or allow switching to System DNS on failure.",
  readerCatLayout: "Layout & Spacing",
  readerCatDisplay: "Display & Visuals",
  readerCatControls: "Controls & Gestures",
  readerCatBehavior: "Reading & Performance",
  openFullSettingsBtn: "Open full settings",
  longPressConfigHint: "Hold to configure",
  scrollTopQuickConfigTitle: "Scroll-to-Top Button",
  orientationQuickConfigTitle: "Screen Rotation",
  orientationCurrentMode: "Screen orientation",
  buttonVisibilityLabel: "Show floating button",
  noGapWebtoonHint: "Auto Webtoon",
};

const V4_VI: V4Dictionary = {
  errUnsupportedSourceTitle: (host) => `Nguồn không được hỗ trợ (${host})`,
  errTimeoutTitle: "Hết thời gian chờ kết nối",
  errHttpStatusTitle: (status) => `Trang nguồn trả về mã lỗi HTTP ${status}`,
  errMissingImagesTitle: "Không tìm thấy ảnh hợp lệ trong chương",
  errInvalidImageTitle: "Định dạng ảnh không hợp lệ hoặc bị hỏng",
  errCorruptedDataTitle: "Dữ liệu bị hỏng hoặc không thể đọc",

  toastSectionReset: "Đã khôi phục mục này về cài đặt mặc định.",
  toastAllSettingsReset: "Đã khôi phục toàn bộ cài đặt mặc định. Truyện và lịch sử của bạn vẫn nguyên vẹn.",

  failedPageSkipped: (n) => `Trang ${n} lỗi (đã bỏ qua)`,
  retryingPage: (n, attempt) => `Đang thử tải lại trang ${n} (lần ${attempt})...`,
  readerResetZoom: "Đặt lại thu phóng",
  quickChapterJump: "Chuyển nhanh đến chương",
  noGapModeLabel: "Chế độ không khoảng cách",
  noGapModeDesc: "Loại bỏ hoàn toàn khoảng cách dọc giữa các trang để đọc dải dài liền mạch.",
  keepScreenOnLabel: "Giữ màn hình luôn sáng khi đọc",
  keepScreenOnDesc: "Ngăn màn hình tự tắt trong lúc bạn đang mở trình đọc truyện.",
  skipBrokenImagesLabel: "Tự bỏ qua ảnh hỏng",
  skipBrokenImagesDesc: "Thu gọn trang ảnh lỗi hoàn toàn thành thẻ nhỏ để không làm gián đoạn việc đọc.",
  chapterDividerFinished: (name) => `Hết ${name}`,
  readerProgressSeek: "Kéo thanh tiến độ để chuyển trang",

  badgeCompleted: "Đã đọc xong",
  unreadBadge: (n) => `Còn ${n} chưa đọc`,
  coverTapResumeHint: "Chạm ảnh bìa để đọc tiếp",
  toastMangaCompletedNoResume: "Bạn đã đọc hết các chương hiện có. Hãy nhấn vào tên truyện để xem danh sách chương.",
  crashRecoveryTitle: "Phiên đọc trước đã bị đóng đột ngột",
  crashRecoveryDesc: (title, chapter) => `Khôi phục đọc tiếp ${title} — ${chapter}?`,
  crashRecoveryResume: "Đọc tiếp ngay",
  completedSection: "Đã đọc xong",
  completedSectionDesc: "Các truyện đã đọc đến chương mới nhất. Khi có chương mới, truyện sẽ tự động quay lại danh sách phía trên.",

  quickJumpPlaceholder: "Chuyển nhanh đến chương...",
  quickJumpGo: "Đi",
  quickJumpNotFound: (q) => `Không tìm thấy chương khớp với "${q}".`,
  hideMangaBtn: "Ẩn truyện",
  hideMangaDesc: "Ẩn truyện khỏi Trang chủ, Lịch sử và Đánh dấu mà không xóa dữ liệu.",
  toastMangaHidden: "Đã ẩn truyện. Bạn có thể hiện lại bất cứ lúc nào trong Cài đặt > Truyện đã ẩn.",
  deleteMangaBtn: "Xóa vĩnh viễn",
  deleteMangaConfirmTitle: "Xóa vĩnh viễn truyện này?",
  deleteMangaConfirmScope: (title) =>
    `Hành động này sẽ xóa vĩnh viễn "${title}" cùng toàn bộ danh sách chương, lịch sử đọc, đánh dấu, thông báo và bộ nhớ đệm ảnh trên thiết bị. Không thể hoàn tác.`,
  deleteMangaConfirmBtn: "Xóa vĩnh viễn",
  toastMangaDeleted: "Đã xóa vĩnh viễn truyện và toàn bộ dữ liệu liên quan.",

  visualPreviewTitle: "Xem trước bố cục trực tiếp",
  previewGapChip: "Khoảng cách",
  previewMarginChip: "Lề ngang",

  diagnosticsSection: "Nhật ký lỗi & Sự cố",
  diagnosticsDesc: "Ghi nhận lỗi gần đây và báo cáo sự cố cục bộ (mật khẩu và thông tin nhạy cảm được tự động ẩn).",
  diagnosticsCount: (n) => `${n} bản ghi nhật ký`,
  diagnosticsRefreshBtn: "Làm mới",
  diagnosticsCopyBtn: "Sao chép JSON",
  diagnosticsExportBtn: "Xuất nhật ký",
  diagnosticsClearBtn: "Xóa hết",
  diagnosticsEmpty: "Chưa ghi nhận lỗi hay sự cố nào.",
  diagnosticsCopied: "Đã sao chép nhật ký lỗi (đã ẩn thông tin nhạy cảm).",
  diagnosticsExported: "Đã xuất tệp nhật ký lỗi.",
  diagnosticsCleared: "Đã xóa toàn bộ nhật ký lỗi.",
  diagnosticsExportFailed: "Không thể xuất nhật ký lỗi.",

  settingsSearchClear: "Xóa tìm kiếm",
  settingsSearchEmpty: (q) => `Không có cài đặt nào khớp với "${q}".`,
  resetSectionBtn: "Đặt lại",
  verticalMarginLabel: (px) => `Lề trái/phải khi cuộn dọc (${px} px)`,
  verticalMarginDesc: "Thêm khoảng trống hai bên lề màn hình ở chế độ đọc dọc.",
  dimLevelDesc: "Điều chỉnh mức độ làm tối các trang nằm ngoài vùng đang tập trung.",
  pageGapDesc: "Khoảng cách giữa các trang bên trong cùng một nhóm trang ngang.",
  snapModeDesc: "Tự căn dừng theo từng trang, từng nhóm trang hoặc cuộn tự do.",
  doubleTapActionLabel: "Thao tác khi chạm đúp",
  doubleTapActionDesc: "Chọn hành động khi bạn chạm nhanh 2 lần trong trình đọc.",
  doubleTapZoom: "Thu phóng (1x ↔ 1.8x)",
  doubleTapToggleToolbar: "Ẩn/hiện thanh công cụ",
  doubleTapNextPage: "Trang kế tiếp / cuộn xuống",
  doubleTapDisabled: "Tắt",
  toolbarAutoHideLabel: "Tự ẩn thanh công cụ sau",
  toolbarAutoHideDesc: "Tự động ẩn thanh điều khiển trình đọc khi không có thao tác.",
  toolbarAutoHideOff: "Tắt (chỉ ẩn thủ công)",
  secondsOption: (sec) => `${sec} giây`,
  autoMarkReadLabel: "Tự đánh dấu đã đọc khi mở chương",
  autoMarkReadDesc: "Đánh dấu chương là đã đọc ngay khi bạn mở chương đó trong trình đọc.",
  readerBgDesc: "Chọn nền tối, nền sáng hoặc tự đồng bộ theo chủ đề ứng dụng.",
  checkIntervalDesc: "Tần suất chạy kiểm tra chương mới ở chế độ nền.",
  speedLimitLabel: "Giới hạn tốc độ mạng toàn cục",
  speedLimitDesc: "Giới hạn tổng băng thông tải ảnh và dữ liệu chương (0 = Không giới hạn).",
  speedLimitUnlimited: "Không giới hạn",
  cachePreservesUserDataNote: "Xóa bộ nhớ đệm chỉ xóa ảnh tải tạm — truyện, lịch sử đọc, đánh dấu và cài đặt vẫn được giữ nguyên.",
  maxCacheDesc: "Ảnh cũ nhất sẽ tự động được dọn dẹp khi bộ nhớ đệm vượt quá giới hạn này.",
  cacheBySourceTitle: "Xóa bộ nhớ đệm theo nguồn",
  cacheBySourceDesc: "Chỉ xóa ảnh tạm thuộc về một trang nguồn cụ thể.",
  cacheByMangaTitle: "Xóa bộ nhớ đệm theo từng truyện",
  cacheByMangaDesc: "Chỉ xóa ảnh tạm của một bộ truyện cụ thể.",
  toastScopedCacheCleared: (target) => `Đã xóa bộ nhớ đệm ảnh của ${target}.`,
  hiddenMangaSection: "Quản lý truyện đã ẩn",
  hiddenMangaDesc: "Khôi phục truyện đã ẩn về Trang chủ hoặc xóa vĩnh viễn khỏi thiết bị.",
  hiddenMangaEmpty: "Chưa có truyện nào bị ẩn.",
  unhideMangaBtn: "Hiện lại",
  toastMangaUnhidden: (title) => `Đã khôi phục "${title}" về thư viện.`,
  resetAllSection: "Đặt lại toàn bộ cài đặt",
  resetAllDesc: "Khôi phục tất cả tùy chỉnh về mặc định ban đầu mà không xóa truyện, lịch sử, đánh dấu hay bộ nhớ đệm.",
  resetAllBtn: "Đặt lại tất cả",
  resetAllConfirmTitle: "Khôi phục toàn bộ cài đặt về mặc định?",
  resetAllConfirmDesc:
    "Mọi tùy chọn giao diện, trình đọc, nút nổi, mạng và nguồn sẽ trở về mặc định. Thư viện truyện, danh sách chương, lịch sử đọc, đánh dấu và bộ nhớ đệm ảnh sẽ KHÔNG bị xóa.",
  resetSectionConfirmDesc: (section) => `Khôi phục cài đặt mục "${section}" về mặc định?`,

  netSystemDnsActiveNote:
    "Đang dùng DNS hệ thống — DNS mã hóa tùy chỉnh đang tắt. Chuyển sang DNS mã hóa để chọn nhà cung cấp.",
  netMissingAccountIdWarn:
    "Vui lòng nhập mã hồ sơ ở trên trước khi bật nhà cung cấp này, hoặc cho phép chuyển về DNS hệ thống khi lỗi.",
  readerCatLayout: "Bố cục & Khoảng cách",
  readerCatDisplay: "Hiển thị & Giao diện",
  readerCatControls: "Điều khiển & Cử chỉ",
  readerCatBehavior: "Đọc truyện & Hiệu năng",
  openFullSettingsBtn: "Mở cài đặt đầy đủ",
  longPressConfigHint: "Nhấn giữ để cấu hình",
  scrollTopQuickConfigTitle: "Nút Cuộn lên đầu trang",
  orientationQuickConfigTitle: "Xoay màn hình",
  orientationCurrentMode: "Hướng màn hình",
  buttonVisibilityLabel: "Hiển thị nút nổi",
  noGapWebtoonHint: "Tự động Webtoon",
};

const V4_ZH: V4Dictionary = {
  ...V4_EN,
  errUnsupportedSourceTitle: (host) => `不支持的来源 (${host})`,
  errTimeoutTitle: "请求超时",
  errHttpStatusTitle: (status) => `网站返回 HTTP ${status}`,
  errMissingImagesTitle: "未找到可读取的图片",
  errInvalidImageTitle: "无效或损坏的图片格式",
  errCorruptedDataTitle: "数据损坏或无法读取",
  toastSectionReset: "已恢复此分区的默认设置。",
  toastAllSettingsReset: "已恢复所有默认设置，书架与阅读历史已完整保留。",
  failedPageSkipped: (n) => `第 ${n} 页加载失败（已跳过）`,
  retryingPage: (n, attempt) => `正在重试第 ${n} 页（第 ${attempt} 次）...`,
  readerResetZoom: "重置缩放",
  quickChapterJump: "快速跳转章节",
  noGapModeLabel: "无间隙模式",
  noGapModeDesc: "移除所有纵向页间空隙，提供无缝条漫阅读体验。",
  keepScreenOnLabel: "阅读时保持屏幕常亮",
  keepScreenOnDesc: "阅读期间防止设备自动息屏。",
  skipBrokenImagesLabel: "自动跳过损坏图片",
  skipBrokenImagesDesc: "将加载失败的图片折叠为紧凑的重试提示条。",
  chapterDividerFinished: (name) => `${name} 已读完`,
  badgeCompleted: "已追完",
  unreadBadge: (n) => `${n} 话未读`,
  toastMangaCompletedNoResume: "已读完所有最新章节，请点击标题查看章节列表。",
  crashRecoveryTitle: "上次阅读会话意外中断",
  crashRecoveryDesc: (title, chapter) => `是否恢复阅读 ${title} — ${chapter}？`,
  crashRecoveryResume: "恢复阅读",
  completedSection: "已追完",
  completedSectionDesc: "已读至最新话的漫画；检测到新章节时会自动回到上方活跃列表。",
  quickJumpPlaceholder: "跳转话数...",
  quickJumpGo: "跳转",
  hideMangaBtn: "隐藏",
  deleteMangaBtn: "永久删除",
  deleteMangaConfirmTitle: "永久删除此漫画？",
  deleteMangaConfirmBtn: "永久删除",
  visualPreviewTitle: "实时布局预览",
  diagnosticsSection: "崩溃与错误日志",
  resetSectionBtn: "重置",
  doubleTapActionLabel: "双击操作",
  doubleTapZoom: "缩放 (1x ↔ 1.8x)",
  doubleTapToggleToolbar: "切换工具栏",
  doubleTapNextPage: "下一页 / 向下滚动",
  doubleTapDisabled: "禁用",
  toolbarAutoHideLabel: "工具栏自动隐藏延迟",
  toolbarAutoHideOff: "关闭",
  secondsOption: (sec) => `${sec} 秒`,
  autoMarkReadLabel: "打开章节时自动标为已读",
  speedLimitLabel: "全局网络限速",
  speedLimitUnlimited: "不限速",
  cacheBySourceTitle: "按来源清除缓存",
  cacheByMangaTitle: "按漫画清除缓存",
  hiddenMangaSection: "已隐藏的漫画",
  unhideMangaBtn: "取消隐藏",
  resetAllSection: "重置全部设置",
  resetAllBtn: "重置全部",
};

const V4_JA: V4Dictionary = {
  ...V4_EN,
  errUnsupportedSourceTitle: (host) => `非対応のソース (${host})`,
  errTimeoutTitle: "リクエストがタイムアウトしました",
  errHttpStatusTitle: (status) => `HTTP ${status} エラーが返されました`,
  errMissingImagesTitle: "読み込める画像が見つかりませんでした",
  errInvalidImageTitle: "無効または破損した画像形式です",
  errCorruptedDataTitle: "データが破損しています",
  toastSectionReset: "このセクションをデフォルトに戻しました。",
  toastAllSettingsReset: "すべての設定をデフォルトに戻しました。ライブラリと履歴は保持されます。",
  readerResetZoom: "ズームをリセット",
  quickChapterJump: "チャプターへジャンプ",
  noGapModeLabel: "隙間なしモード",
  keepScreenOnLabel: "閲覧中は画面をオンに保つ",
  skipBrokenImagesLabel: "壊れた画像をスキップ",
  badgeCompleted: "読了",
  unreadBadge: (n) => `未読 ${n}`,
  toastMangaCompletedNoResume: "最新話まで読み終えています。タイトルをタップして一覧を開けます。",
  crashRecoveryTitle: "前回の閲覧セッションが異常終了しました",
  crashRecoveryResume: "再開する",
  completedSection: "読了済み",
  quickJumpPlaceholder: "話数へ移動...",
  quickJumpGo: "移動",
  hideMangaBtn: "非表示",
  deleteMangaBtn: "完全に削除",
  deleteMangaConfirmBtn: "完全に削除",
  visualPreviewTitle: "リアルタイムレイアウトプレビュー",
  diagnosticsSection: "クラッシュ・エラーログ",
  resetSectionBtn: "リセット",
  doubleTapActionLabel: "ダブルタップ動作",
  toolbarAutoHideLabel: "ツールバー自動非表示",
  autoMarkReadLabel: "開いたチャプターを自動で既読にする",
  speedLimitLabel: "グローバル通信速度制限",
  speedLimitUnlimited: "無制限",
  hiddenMangaSection: "非表示のマンガ",
  unhideMangaBtn: "表示に戻す",
  resetAllSection: "すべての設定をリセット",
  resetAllBtn: "すべてリセット",
};

const V4_RU: V4Dictionary = {
  ...V4_EN,
  errUnsupportedSourceTitle: (host) => `Неподдерживаемый источник (${host})`,
  errTimeoutTitle: "Время ожидания истекло",
  errHttpStatusTitle: (status) => `Сайт вернул HTTP ${status}`,
  badgeCompleted: "Прочитано",
  unreadBadge: (n) => `Новых: ${n}`,
  completedSection: "Прочитано",
  hideMangaBtn: "Скрыть",
  deleteMangaBtn: "Удалить навсегда",
  visualPreviewTitle: "Предпросмотр макета",
  diagnosticsSection: "Журнал ошибок и сбоев",
  resetSectionBtn: "Сброс",
  noGapModeLabel: "Без отступов",
  keepScreenOnLabel: "Не выключать экран",
  speedLimitLabel: "Ограничение скорости сети",
  speedLimitUnlimited: "Без лимита",
  hiddenMangaSection: "Скрытая манга",
  unhideMangaBtn: "Показать",
  resetAllSection: "Сбросить все настройки",
  resetAllBtn: "Сбросить всё",
};

const V4_KO: V4Dictionary = {
  ...V4_EN,
  errUnsupportedSourceTitle: (host) => `지원하지 않는 소스 (${host})`,
  errTimeoutTitle: "요청 시간 초과",
  errHttpStatusTitle: (status) => `웹사이트 HTTP ${status} 오류`,
  badgeCompleted: "완독",
  unreadBadge: (n) => `${n}화 안 읽음`,
  completedSection: "완독",
  hideMangaBtn: "숨기기",
  deleteMangaBtn: "영구 삭제",
  visualPreviewTitle: "실시간 레이아웃 미리보기",
  diagnosticsSection: "충돌 및 오류 로그",
  resetSectionBtn: "초기화",
  noGapModeLabel: "여백 없음 모드",
  keepScreenOnLabel: "읽는 동안 화면 켜짐 유지",
  speedLimitLabel: "전역 네트워크 속도 제한",
  speedLimitUnlimited: "무제한",
  hiddenMangaSection: "숨긴 만화",
  unhideMangaBtn: "숨기기 해제",
  resetAllSection: "모든 설정 초기화",
  resetAllBtn: "전체 초기화",
};

const V4_TH: V4Dictionary = {
  ...V4_EN,
  errUnsupportedSourceTitle: (host) => `ไม่รองรับแหล่งที่มา (${host})`,
  errTimeoutTitle: "หมดเวลาเชื่อมต่อ",
  errHttpStatusTitle: (status) => `เว็บไซต์ตอบกลับ HTTP ${status}`,
  badgeCompleted: "อ่านจบแล้ว",
  unreadBadge: (n) => `ยังไม่อ่าน ${n}`,
  completedSection: "อ่านจบแล้ว",
  hideMangaBtn: "ซ่อน",
  deleteMangaBtn: "ลบถาวร",
  visualPreviewTitle: "ตัวอย่างการจัดวางแบบเรียลไทม์",
  diagnosticsSection: "บันทึกข้อผิดพลาดและปัญหา",
  resetSectionBtn: "รีเซ็ต",
  noGapModeLabel: "โหมดไร้ช่องว่าง",
  keepScreenOnLabel: "เปิดหน้าจอค้างไว้ขณะอ่าน",
  speedLimitLabel: "จำกัดความเร็วเครือข่ายทั้งหมด",
  speedLimitUnlimited: "ไม่จำกัด",
  hiddenMangaSection: "มังงะที่ซ่อนไว้",
  unhideMangaBtn: "เลิกซ่อน",
  resetAllSection: "รีเซ็ตการตั้งค่าทั้งหมด",
  resetAllBtn: "รีเซ็ตทั้งหมด",
};

const V4_DICTIONARIES: Record<Language, V4Dictionary> = {
  en: V4_EN,
  vi: V4_VI,
  zh: V4_ZH,
  ja: V4_JA,
  ru: V4_RU,
  ko: V4_KO,
  th: V4_TH,
};

export interface V5Dictionary {
  clearUrlBtn: string;
  pasteUrlBtn: string;
  clipboardEmptyError: string;
  clipboardPermissionError: string;
  clipboardUnsupportedError: string;

  errDnsFailureTitle: (host: string) => string;
  errTlsFailureTitle: (host: string) => string;
  errRateLimitedTitle: string;
  errAccessRestrictedTitle: (host: string, status: number) => string;
  errApiFailureTitle: (service: string) => string;
  errMissingMetadataTitle: string;

  browseTitle: string;
  browseSearchPlaceholder: string;
  browseSearchBtn: string;
  browseCategoriesLabel: string;
  browseResultsCount: (n: number) => string;
  browseEmptyTitle: string;
  browseEmptyDesc: string;
  browsePrevPage: string;
  browseNextPage: string;
  browsePageIndicator: (cur: number, total: number | null) => string;
  browseOpeningManga: string;
  floatingScreenBrowse: string;

  mangaAltTitlesLabel: string;
  mangaAuthorsLabel: string;
  mangaArtistsLabel: string;
  mangaStatusLabel: string;
  mangaGenresLabel: string;
  mangaSynopsisLabel: string;
  mangaLangFilterLabel: string;
  mangaLangAll: string;

  navigationSpeedLabel: (speed: number) => string;
  navigationSpeedDesc: string;

  diagnosticsSavedTitle: string;
  diagnosticsCopyPathBtn: string;
  diagnosticsPathCopied: string;
  diagnosticsSaveFailed: (reason: string) => string;

  releaseStatusUpToDate: (version: string) => string;
  releaseStatusChecking: string;
  releaseStatusServerUnavailable: string;
  releaseStatusInvalidMetadata: string;
  releaseStatusRateLimited: string;
  releaseStatusNetworkError: string;
  appFullscreenEnter: string;
  appFullscreenExit: string;

  prevChapter: string;

  settingsTabGeneral: string;
  settingsTabReader: string;
  settingsTabFloating: string;
  settingsTabNetwork: string;
  settingsTabStorage: string;
  settingsTabSystem: string;
  settingsAutoSavedChip: string;
  settingsQuickDnsOn: string;
  settingsQuickDnsOff: string;
  settingsFloatPreviewTitle: string;
  settingsBySourceTabLabel: (count: number) => string;
  settingsByMangaTabLabel: (count: number) => string;
  settingsHiddenTabLabel: (count: number) => string;
  settingsSearchOpenBtn: string;
  settingsActiveButtonsCount: (count: number) => string;
  settingsUpToDateShort: string;

  errContentProtectedTitle: (host: string) => string;
  errContentProtectedDetail: string;
  openInBrowserBtn: string;
  readInWebViewBtn: string;
  urlToWebViewBtn: string;
  urlToWebViewTitle: string;
  urlToWebViewHint: string;
  urlToWebViewInvalid: string;
  urlToWebViewOpenBtn: string;
  urlToWebViewPasteBtn: string;
  perMangaSettingsBadge: string;
  perMangaSettingsHint: string;
  resetMangaSettingsBtn: string;
  toastMangaSettingsReset: string;
  webPausedAtLabel: string;
  webSourceLinkLabel: string;
  webReadingModeBadge: string;
}

const V5_EN: V5Dictionary = {
  clearUrlBtn: "Clear URL",
  pasteUrlBtn: "Paste",
  clipboardEmptyError: "Clipboard is empty.",
  clipboardPermissionError: "Clipboard access was denied. Paste directly into the input box.",
  clipboardUnsupportedError: "Clipboard paste is not supported in this environment.",

  errDnsFailureTitle: (host) => `DNS lookup failed (${host})`,
  errTlsFailureTitle: (host) => `TLS/SSL connection failed (${host})`,
  errRateLimitedTitle: "Rate limited by website (HTTP 429)",
  errAccessRestrictedTitle: (host, status) => `Access restricted on ${host} (HTTP ${status})`,
  errApiFailureTitle: (service) => `${service} API error`,
  errMissingMetadataTitle: "Missing required manga metadata",

  browseTitle: "Catalog Browser",
  browseSearchPlaceholder: "Search manga on this website...",
  browseSearchBtn: "Search",
  browseCategoriesLabel: "Categories",
  browseResultsCount: (n) => `${n} ${n === 1 ? "title" : "titles"}`,
  browseEmptyTitle: "No manga entries found",
  browseEmptyDesc: "Try another search query, category, or page.",
  browsePrevPage: "Previous",
  browseNextPage: "Next",
  browsePageIndicator: (cur, total) => (total ? `Page ${cur} / ${total}` : `Page ${cur}`),
  browseOpeningManga: "Opening manga...",
  floatingScreenBrowse: "Catalog",

  mangaAltTitlesLabel: "Alternative titles",
  mangaAuthorsLabel: "Author",
  mangaArtistsLabel: "Artist",
  mangaStatusLabel: "Status",
  mangaGenresLabel: "Genres",
  mangaSynopsisLabel: "Synopsis",
  mangaLangFilterLabel: "Language",
  mangaLangAll: "All",

  navigationSpeedLabel: (speed) => `Scroll & Navigation Speed (${speed}/10)`,
  navigationSpeedDesc:
    "Controls smooth vertical scrolling speed and horizontal mouse-wheel/keyboard stepping responsiveness (without adding horizontal slide animations).",

  diagnosticsSavedTitle: "Diagnostic log exported to:",
  diagnosticsCopyPathBtn: "Copy Path",
  diagnosticsPathCopied: "Log file path copied to clipboard.",
  diagnosticsSaveFailed: (reason) => `Failed to export diagnostic log file: ${reason}`,

  releaseStatusUpToDate: (version) => `Up to date — you are running the latest version (v${version}).`,
  releaseStatusChecking: "Checking for application updates...",
  releaseStatusServerUnavailable: "Update server is currently unavailable. Please try again later.",
  releaseStatusInvalidMetadata: "Update server returned invalid release metadata.",
  releaseStatusRateLimited: "Update check rate-limited by GitHub. Please try again later.",
  releaseStatusNetworkError: "Network failure while checking for updates.",
  appFullscreenEnter: "Enter Fullscreen (F11)",
  appFullscreenExit: "Windowed Mode (F11)",

  prevChapter: "Previous Chapter",

  settingsTabGeneral: "General",
  settingsTabReader: "Reader",
  settingsTabFloating: "Floating",
  settingsTabNetwork: "Network",
  settingsTabStorage: "Storage",
  settingsTabSystem: "System",
  settingsAutoSavedChip: "Auto-saved",
  settingsQuickDnsOn: "DNS On",
  settingsQuickDnsOff: "DNS Off",
  settingsFloatPreviewTitle: "Edge preview",
  settingsBySourceTabLabel: (count) => `By source (${count})`,
  settingsByMangaTabLabel: (count) => `By manga (${count})`,
  settingsHiddenTabLabel: (count) => `Hidden (${count})`,
  settingsSearchOpenBtn: "Open",
  settingsActiveButtonsCount: (count) => `${count} active`,
  settingsUpToDateShort: "Up to date",

  errContentProtectedTitle: (host) => `${host} uses browser-only display protection`,
  errContentProtectedDetail:
    "This chapter uses browser-only display protection that prevents direct image reading inside external apps. Open the chapter in your browser to read it.",
  openInBrowserBtn: "Open in browser",
  readInWebViewBtn: "Read in WebView",
  urlToWebViewBtn: "Open URL in WebView",
  urlToWebViewTitle: "Open URL in WebView",
  urlToWebViewHint:
    "Paste a manga or chapter URL to read directly in the in-app WebView with AI translation.",
  urlToWebViewInvalid: "Enter a valid manga or chapter URL (http:// or https://).",
  urlToWebViewOpenBtn: "Open WebView",
  urlToWebViewPasteBtn: "Paste",
  perMangaSettingsBadge: "Custom settings for this manga",
  perMangaSettingsHint: "Changes here apply only to this manga.",
  resetMangaSettingsBtn: "Reset to global default",
  toastMangaSettingsReset: "Restored global default reader settings for this manga.",
  webPausedAtLabel: "Paused at",
  webSourceLinkLabel: "Original link",
  webReadingModeBadge: "Browser reading",
};

const V5_VI: V5Dictionary = {
  clearUrlBtn: "Xóa URL",
  pasteUrlBtn: "Dán",
  clipboardEmptyError: "Bộ nhớ tạm đang trống.",
  clipboardPermissionError: "Không có quyền đọc bộ nhớ tạm. Vui lòng dán trực tiếp vào ô nhập.",
  clipboardUnsupportedError: "Môi trường này không hỗ trợ nút dán tự động.",

  errDnsFailureTitle: (host) => `Lỗi phân giải DNS (${host})`,
  errTlsFailureTitle: (host) => `Lỗi kết nối TLS/SSL (${host})`,
  errRateLimitedTitle: "Trang nguồn giới hạn tần suất (HTTP 429)",
  errAccessRestrictedTitle: (host, status) => `Trang ${host} từ chối truy cập (HTTP ${status})`,
  errApiFailureTitle: (service) => `Lỗi API ${service}`,
  errMissingMetadataTitle: "Thiếu thông tin truyện bắt buộc",

  browseTitle: "Duyệt danh mục",
  browseSearchPlaceholder: "Tìm truyện trên nguồn này...",
  browseSearchBtn: "Tìm",
  browseCategoriesLabel: "Danh mục",
  browseResultsCount: (n) => `${n} truyện`,
  browseEmptyTitle: "Không tìm thấy truyện nào",
  browseEmptyDesc: "Vui lòng thử từ khóa, thể loại hoặc trang khác.",
  browsePrevPage: "Trang trước",
  browseNextPage: "Trang sau",
  browsePageIndicator: (cur, total) => (total ? `Trang ${cur} / ${total}` : `Trang ${cur}`),
  browseOpeningManga: "Đang mở truyện...",
  floatingScreenBrowse: "Danh mục",

  mangaAltTitlesLabel: "Tên khác",
  mangaAuthorsLabel: "Tác giả",
  mangaArtistsLabel: "Họa sĩ",
  mangaStatusLabel: "Trạng thái",
  mangaGenresLabel: "Thể loại",
  mangaSynopsisLabel: "Giới thiệu",
  mangaLangFilterLabel: "Ngôn ngữ",
  mangaLangAll: "Tất cả",

  navigationSpeedLabel: (speed) => `Tốc độ cuộn & điều hướng (${speed}/10)`,
  navigationSpeedDesc:
    "Điều chỉnh tốc độ cuộn mượt ở chế độ dọc và độ nhạy con lăn/phím ở chế độ ngang (không tạo hiệu ứng trượt trang ngang).",

  diagnosticsSavedTitle: "Đã lưu tệp nhật ký lỗi tại:",
  diagnosticsCopyPathBtn: "Sao chép đường dẫn",
  diagnosticsPathCopied: "Đã sao chép đường dẫn tệp nhật ký.",
  diagnosticsSaveFailed: (reason) => `Xuất tệp nhật ký lỗi thất bại: ${reason}`,

  releaseStatusUpToDate: (version) => `Đã là bản mới nhất — bạn đang dùng RtMaga v${version}.`,
  releaseStatusChecking: "Đang kiểm tra bản cập nhật ứng dụng...",
  releaseStatusServerUnavailable: "Máy chủ cập nhật hiện không khả dụng. Vui lòng thử lại sau.",
  releaseStatusInvalidMetadata: "Dữ liệu phát hành từ máy chủ không hợp lệ.",
  releaseStatusRateLimited: "Đã chạm giới hạn kiểm tra của GitHub. Vui lòng thử lại sau.",
  releaseStatusNetworkError: "Lỗi mạng khi kiểm tra bản cập nhật.",
  appFullscreenEnter: "Toàn màn hình (F11)",
  appFullscreenExit: "Chế độ cửa sổ (F11)",

  prevChapter: "Chương trước",

  settingsTabGeneral: "Chung",
  settingsTabReader: "Trình đọc",
  settingsTabFloating: "Nút nổi",
  settingsTabNetwork: "Mạng",
  settingsTabStorage: "Lưu trữ",
  settingsTabSystem: "Hệ thống",
  settingsAutoSavedChip: "Tự lưu",
  settingsQuickDnsOn: "DNS bật",
  settingsQuickDnsOff: "DNS tắt",
  settingsFloatPreviewTitle: "Vị trí thực tế",
  settingsBySourceTabLabel: (count) => `Theo nguồn (${count})`,
  settingsByMangaTabLabel: (count) => `Theo truyện (${count})`,
  settingsHiddenTabLabel: (count) => `Truyện ẩn (${count})`,
  settingsSearchOpenBtn: "Mở",
  settingsActiveButtonsCount: (count) => `${count} đang bật`,
  settingsUpToDateShort: "Bản mới nhất",

  errContentProtectedTitle: (host) => `${host} bảo vệ hiển thị chỉ trên trình duyệt`,
  errContentProtectedDetail:
    "Chương này sử dụng cơ chế bảo vệ hiển thị chỉ dành cho trình duyệt nên ứng dụng không thể đọc trực tiếp ảnh gốc. Vui lòng mở chương trên trình duyệt ngoài để đọc.",
  openInBrowserBtn: "Mở trên trình duyệt",
  readInWebViewBtn: "Đọc bằng WebView",
  urlToWebViewBtn: "Mở URL bằng WebView",
  urlToWebViewTitle: "Mở URL bằng WebView",
  urlToWebViewHint:
    "Dán đường dẫn truyện hoặc chương để đọc trực tiếp trong WebView nội bộ kèm dịch AI.",
  urlToWebViewInvalid: "Vui lòng nhập đường dẫn truyện hoặc chương hợp lệ (http:// hoặc https://).",
  urlToWebViewOpenBtn: "Mở WebView",
  urlToWebViewPasteBtn: "Dán",
  perMangaSettingsBadge: "Cài đặt riêng truyện này",
  perMangaSettingsHint: "Thay đổi ở đây chỉ áp dụng riêng cho truyện này.",
  resetMangaSettingsBtn: "Về mặc định chung",
  toastMangaSettingsReset: "Đã khôi phục cài đặt đọc mặc định chung cho truyện này.",
  webPausedAtLabel: "Đang dừng tại",
  webSourceLinkLabel: "Liên kết gốc",
  webReadingModeBadge: "Đọc trên trình duyệt",
};

const V5_DICTIONARIES: Record<Language, V5Dictionary> = {
  en: V5_EN,
  vi: V5_VI,
  ...V5_EXTRA_LOCALES,
};

export interface V6Dictionary {
  errGroupSourceDetection: string;
  errGroupChapterId: string;
  errGroupContentLoading: string;
  errGroupImageExtraction: string;
  errGroupAccessPermission: string;
  errGroupUnsupportedFormat: string;
  errGroupNetwork: string;

  errActionOpenBrowserReading: string;
  errActionOpenOriginalSite: string;
  errActionNetworkSettings: string;
  errActionCopyDiagnostics: string;
  errDiagnosticsCopied: string;
  downloadProgressLabel: (done: number, total: number) => string;
  downloadImagesProgress: (done: number, total: number) => string;
  downloadStatusDownloading: string;
  downloadStatusDone: string;
  downloadStatusPartial: string;
  downloadStatusFailed: string;
  downloadStatusCancelled: string;
  downloadStatusPending: string;
  downloadCancelBtn: string;
  downloadResumeBtn: string;
  downloadRetryChapterBtn: string;
  chapterNotDownloadedToast: string;
  errLoginOrPaidUnsupported: string;
  errInsufficientStorage: string;

  errTechDetailsToggle: string;
  errTechCode: string;
  errTechDomain: string;
  errTechPageType: string;
  errTechConfidence: string;
  errTechStage: string;
  errTechHttpStatus: string;
  errTechContentType: string;
  errTechBytes: string;
  errTechCandidates: string;
  errTechValidated: string;
  errTechAdapter: string;
  errTechStrategies: string;
  errTechFinalUrl: string;
  errTechBrowserErrors: string;
  errTechEvidence: string;

  navOrderSection: string;
  navOrderDesc: string;
  navResetOrderBtn: string;
}

const V6_EN: V6Dictionary = {
  downloadProgressLabel: (done, total) => `Downloaded ${done} / ${total} chapters`,
  downloadImagesProgress: (done, total) => `${done} / ${total} pages`,
  downloadStatusDownloading: "Downloading",
  downloadStatusDone: "Downloaded",
  downloadStatusPartial: "Partially downloaded",
  downloadStatusFailed: "Download failed",
  downloadStatusCancelled: "Paused",
  downloadStatusPending: "Queued",
  downloadCancelBtn: "Cancel",
  downloadResumeBtn: "Resume",
  downloadRetryChapterBtn: "Retry",
  chapterNotDownloadedToast: "This chapter is not downloaded yet.",
  errLoginOrPaidUnsupported: "This site requires login or payment and is not supported.",
  errInsufficientStorage: "Not enough free storage (need at least 150 MB).",
  errGroupSourceDetection: "Source detection failure",
  errGroupChapterId: "Chapter identification failure",
  errGroupContentLoading: "Content loading failure",
  errGroupImageExtraction: "Image extraction failure",
  errGroupAccessPermission: "Access permission failure",
  errGroupUnsupportedFormat: "Unsupported technical format",
  errGroupNetwork: "Network & server issue",

  errActionOpenBrowserReading: "Open in browser reading mode",
  errActionOpenOriginalSite: "Open original website",
  errActionNetworkSettings: "Network & Proxy Settings",
  errActionCopyDiagnostics: "Copy diagnostic report",
  errDiagnosticsCopied: "Diagnostic report copied (sensitive data hidden).",

  errTechDetailsToggle: "Technical diagnostic details",
  errTechCode: "Error code",
  errTechDomain: "Domain",
  errTechPageType: "Page type",
  errTechConfidence: "Confidence",
  errTechStage: "Failed stage",
  errTechHttpStatus: "HTTP status",
  errTechContentType: "Content type",
  errTechBytes: "Response size",
  errTechCandidates: "Image candidates",
  errTechValidated: "Validated images",
  errTechAdapter: "Source handler",
  errTechStrategies: "Methods attempted",
  errTechFinalUrl: "Final URL (private data hidden)",
  errTechBrowserErrors: "Browser execution errors",
  errTechEvidence: "Inspected signals & details",

  navOrderSection: "Navigation order",
  navOrderDesc: "Reorder sidebar & bottom navigation tabs",
  navResetOrderBtn: "Reset order",
};

const V6_VI: V6Dictionary = {
  downloadProgressLabel: (done, total) => `Đã tải ${done} / ${total} chương`,
  downloadImagesProgress: (done, total) => `${done} / ${total} ảnh`,
  downloadStatusDownloading: "Đang tải",
  downloadStatusDone: "Đã tải xong",
  downloadStatusPartial: "Tải một phần",
  downloadStatusFailed: "Tải lỗi",
  downloadStatusCancelled: "Đã tạm dừng",
  downloadStatusPending: "Chờ tải",
  downloadCancelBtn: "Hủy tải",
  downloadResumeBtn: "Tiếp tục tải",
  downloadRetryChapterBtn: "Thử lại",
  chapterNotDownloadedToast: "Chương này chưa tải xong, vui lòng đợi.",
  errLoginOrPaidUnsupported: "Trang này yêu cầu đăng nhập hoặc trả phí nên không hỗ trợ.",
  errInsufficientStorage: "Bộ nhớ trống không đủ (cần ít nhất 150 MB).",
  errGroupSourceDetection: "Lỗi nhận diện nguồn",
  errGroupChapterId: "Lỗi xác định chương",
  errGroupContentLoading: "Lỗi tải nội dung",
  errGroupImageExtraction: "Lỗi trích xuất ảnh",
  errGroupAccessPermission: "Lỗi quyền truy cập",
  errGroupUnsupportedFormat: "Định dạng kỹ thuật không hỗ trợ",
  errGroupNetwork: "Lỗi mạng & máy chủ",

  errActionOpenBrowserReading: "Đọc qua trình duyệt",
  errActionOpenOriginalSite: "Mở trang nguồn gốc",
  errActionNetworkSettings: "Cài đặt mạng & Máy chủ trung gian",
  errActionCopyDiagnostics: "Sao chép báo cáo chẩn đoán",
  errDiagnosticsCopied: "Đã sao chép báo cáo chẩn đoán (đã ẩn dữ liệu nhạy cảm).",

  errTechDetailsToggle: "Chi tiết chẩn đoán kỹ thuật",
  errTechCode: "Mã lỗi",
  errTechDomain: "Tên miền",
  errTechPageType: "Loại trang",
  errTechConfidence: "Độ tin cậy",
  errTechStage: "Giai đoạn lỗi",
  errTechHttpStatus: "Mã HTTP",
  errTechContentType: "Loại nội dung",
  errTechBytes: "Kích thước phản hồi",
  errTechCandidates: "Ảnh phát hiện",
  errTechValidated: "Ảnh hợp lệ",
  errTechAdapter: "Bộ xử lý nguồn",
  errTechStrategies: "Các phương thức đã thử",
  errTechFinalUrl: "URL đích (đã ẩn dữ liệu riêng tư)",
  errTechBrowserErrors: "Lỗi thực thi trình duyệt",
  errTechEvidence: "Tín hiệu & chi tiết đã quét",

  navOrderSection: "Thứ tự thanh điều hướng",
  navOrderDesc: "Sắp xếp vị trí Trang chủ, Nguồn, Đánh dấu, Lịch sử, Cài đặt",
  navResetOrderBtn: "Đặt lại thứ tự",
};

const V6_DICTIONARIES: Record<Language, V6Dictionary> = {
  en: V6_EN,
  vi: V6_VI,
  ...V6_EXTRA_LOCALES,
};

export interface V7Dictionary {
  navSources: string;
  sourcesPageTitle: string;
  sourcesPageSubtitle: string;
  suppSourcesTitle: string;
  suppSourcesDesc: string;
  sourcesSearchPlaceholder: string;
  sourcesSearchBtn: string;
  sourcesAddBtn: string;
  sourcesFilterPlaceholder: string;
  sourcesEmptyTitle: string;
  sourcesEmptyDesc: string;
  sourcesSearchEmpty: string;
  sourcesAddModalTitle: string;
  sourcesAddUrlLabel: string;
  sourcesAddUrlPlaceholder: string;
  sourcesAddNameLabel: string;
  sourcesAddNamePlaceholder: string;
  sourcesSaveBtn: string;
  sourcesEditModalTitle: string;
  sourcesMirrorLabel: string;
  sourcesBrowseBtn: string;
  sourcesEditBtn: string;
  sourcesMoveToSuppBtn: string;
  sourcesMoveToMainBtn: string;
  sourcesDeleteBtn: string;
  sourcesDeleteConfirm: (name: string) => string;
  sourcesEnabledLabel: string;
  sourcesDisabledBadge: string;
  sourcesAddedToast: (name: string, supp: boolean) => string;
  sourcesUpdatedToast: string;
  sourcesDeletedToast: string;
  sourcesMovedToast: string;
  sourcesResultsHeading: (query: string, count: number) => string;
  sourcesClearSearchBtn: string;

  cbzDropTitle: string;
  cbzDropSubtitle: string;
  cbzPickBtn: string;
  cbzPickFolderBtn: string;
  cbzImporting: string;
  cbzImportedToast: (title: string, chapters: number) => string;
  cbzAddChaptersBtn: string;
  cbzLocalBadge: string;
  cbzNoSupportedFilesToast: string;
  errEncryptedArchiveTitle: string;
  errUnsupportedFormatTitle: string;

  tachibkModalTitle: string;
  tachibkMetadataNote: string;
  tachibkStatTitles: string;
  tachibkStatMatched: string;
  tachibkStatCategories: string;
  tachibkStatReadChapters: string;
  tachibkOptSyncProgress: string;
  tachibkOptImportCatalog: string;
  tachibkOptImportCategories: string;
  tachibkOptImportBookmarks: string;
  tachibkSearchPlaceholder: string;
  tachibkFilterAll: string;
  tachibkFilterMatched: string;
  tachibkFilterUnmatched: string;
  tachibkSelectVisible: string;
  tachibkClearVisible: string;
  tachibkMatchLocalBadge: string;
  tachibkMatchLibraryBadge: string;
  tachibkMatchCatalogBadge: string;
  tachibkMetadataOnlyBadge: string;
  tachibkSkippedHint: string;
  tachibkChaptersReadProgress: (read: number, total: number) => string;
  tachibkImportBtn: (count: number) => string;
  tachibkImportingBtn: string;
  tachibkImportSummary: (matched: number, catalog: number) => string;
  tachibkImportedToast: (linked: number, catalog: number, chaptersRead: number) => string;
  tachibkEmptyEntries: string;
  tachibkCatalogSiteBadge: string;
  tachibkCatalogShortBadge: string;
  tachibkCatalogBanner: string;
  tachibkCatalogChapterNoFilesToast: string;

  webFilterTitle: string;
  webFilterTagsLabel: string;
  webFilterTagSearchPlaceholder: string;
  webFilterTagHint: string;
  webFilterMinChaptersLabel: string;
  webFilterAnyOption: string;
  webFilterUpdatedLabel: string;
  webFilterUpdated24h: string;
  webFilterUpdated7d: string;
  webFilterUpdated30d: string;
  webFilterUpdated365d: string;
  webFilterApplyBtn: string;
  webFilterResetBtn: string;
  webFilterLoadingSchema: string;
  webFilterActiveCount: (n: number) => string;
  webFilterMoreTags: (n: number) => string;
  webFilterShowLessTags: string;
  sourcesFilterThisSiteBtn: string;
  browseJumpPagePlaceholder: string;
  browseJumpGoBtn: string;

  sortByLabel: string;
  sortDateAdded: string;
  sortTitleName: string;
  sortDesc: string;
  sortAsc: string;

  readMoreDesc: string;
  showLessDesc: string;
  showMoreTags: (n: number) => string;
  showLessTags: string;

  feedbackSectionTitle: string;
  feedbackSectionDesc: string;
  feedbackKindLabel: string;
  feedbackKindBug: string;
  feedbackKindSuggestion: string;
  feedbackTitleLabel: string;
  feedbackTitlePlaceholder: string;
  feedbackDescLabel: string;
  feedbackDescPlaceholder: string;
  feedbackAttachLogsLabel: string;
  feedbackAttachLogsDesc: string;
  feedbackSelectLogsHint: string;
  feedbackSelectAllLogs: string;
  feedbackClearSelectedLogs: string;
  feedbackSelectedCount: (n: number) => string;
  feedbackNoLogsAvailable: string;
  feedbackOpenGithubBtn: string;
  feedbackCopyMarkdownBtn: string;
  feedbackSaveFileBtn: string;
  feedbackTitleRequired: string;
  feedbackCopiedToast: string;
  feedbackOpenedGithubToast: (truncated: boolean) => string;
  feedbackSavedFileToast: (path: string) => string;
  feedbackReportSourceShortcut: string;
}

const V7_EN: V7Dictionary = {
  navSources: "Sources",
  sourcesPageTitle: "Sources",
  sourcesPageSubtitle: "Search across saved comic sources or browse catalogs directly",
  suppSourcesTitle: "Supplemental Sources",
  suppSourcesDesc:
    "Sources marked with 18+ / mature signals or moved here stay isolated from the main Sources tab.",
  sourcesSearchPlaceholder: "Search manga title across sources or paste URL...",
  sourcesSearchBtn: "Search",
  sourcesAddBtn: "Add Source",
  sourcesFilterPlaceholder: "Filter saved sources...",
  sourcesEmptyTitle: "No saved sources yet",
  sourcesEmptyDesc: "Add a comic website URL or open any manga/catalog link to record its source automatically.",
  sourcesSearchEmpty: "No matching results returned from enabled sources.",
  sourcesAddModalTitle: "Add Manga Source",
  sourcesAddUrlLabel: "Website URL",
  sourcesAddUrlPlaceholder: "https://example.com",
  sourcesAddNameLabel: "Custom Name (optional)",
  sourcesAddNamePlaceholder: "Auto-detect from website",
  sourcesSaveBtn: "Save",
  sourcesEditModalTitle: "Edit Source & Mirror",
  sourcesMirrorLabel: "Mirror Domain / Base URL",
  sourcesBrowseBtn: "Browse",
  sourcesEditBtn: "Edit",
  sourcesMoveToSuppBtn: "Move to Supplemental",
  sourcesMoveToMainBtn: "Move to Sources",
  sourcesDeleteBtn: "Delete",
  sourcesDeleteConfirm: (name: string) => `Remove source "${name}" from your saved list?`,
  sourcesEnabledLabel: "Included in search",
  sourcesDisabledBadge: "Disabled",
  sourcesAddedToast: (name: string, supp: boolean) =>
    supp
      ? `Saved "${name}" into Settings -> Supplemental Sources.`
      : `Saved "${name}" to Sources.`,
  sourcesUpdatedToast: "Updated saved source.",
  sourcesDeletedToast: "Deleted saved source.",
  sourcesMovedToast: "Updated source category.",
  sourcesResultsHeading: (query: string, count: number) => `Search "${query}" · ${count} results`,
  sourcesClearSearchBtn: "Back to sources",

  cbzDropTitle: "Import local comics, ebooks, folders, or backup files",
  cbzDropSubtitle:
    "Drop archives (.cbz, .cbr, .cb7, .cbt, .epub, .pdf), folders, images, or external backups (.tachibk, .proto.gz).",
  cbzPickBtn: "Choose files",
  cbzPickFolderBtn: "Folder",
  cbzImporting: "Importing...",
  cbzImportedToast: (title: string, chapters: number) => `Imported "${title}" (${chapters} chapter(s)).`,
  cbzAddChaptersBtn: "Add local chapters",
  cbzLocalBadge: "Local",
  cbzNoSupportedFilesToast: "No supported comic archives, documents, images, or .tachibk backups were found.",
  errEncryptedArchiveTitle: "Encrypted or password-protected file",
  errUnsupportedFormatTitle: "Unsupported file format",

  tachibkModalTitle: "External Backup (.tachibk)",
  tachibkMetadataNote:
    "External .tachibk backups import library details, categories, and reading progress (auto-linking to matching local files in RtMaga) rather than offline page images.",
  tachibkStatTitles: "Titles",
  tachibkStatMatched: "Matched local / library",
  tachibkStatCategories: "Categories",
  tachibkStatReadChapters: "Chapters read",
  tachibkOptSyncProgress: "Sync reading progress",
  tachibkOptImportCatalog: "Import details-only entries",
  tachibkOptImportCategories: "Import categories as tags",
  tachibkOptImportBookmarks: "Import library bookmarks",
  tachibkSearchPlaceholder: "Search title, author, source, or category...",
  tachibkFilterAll: "All",
  tachibkFilterMatched: "Matched",
  tachibkFilterUnmatched: "Details only",
  tachibkSelectVisible: "Select visible",
  tachibkClearVisible: "Clear visible",
  tachibkMatchLocalBadge: "Linked · Local",
  tachibkMatchLibraryBadge: "Matched · Library",
  tachibkMatchCatalogBadge: "Matched · Catalog",
  tachibkMetadataOnlyBadge: "Details only",
  tachibkSkippedHint: "Skipped (details-only off)",
  tachibkChaptersReadProgress: (read: number, total: number) => `${read}/${total} read`,
  tachibkImportBtn: (count: number) => `Import ${count} title${count === 1 ? "" : "s"}`,
  tachibkImportingBtn: "Importing backup...",
  tachibkImportSummary: (matched: number, catalog: number) =>
    `${matched} matched · ${catalog} details-only`,
  tachibkImportedToast: (linked: number, catalog: number, chaptersRead: number) =>
    `Backup imported: ${linked} matched, ${catalog} catalog added, ${chaptersRead} chapters synced.`,
  tachibkEmptyEntries: "No matching titles in this backup.",
  tachibkCatalogSiteBadge: "Catalog · No local files",
  tachibkCatalogShortBadge: "Details only",
  tachibkCatalogBanner:
    "Imported as library details and reading progress from an external .tachibk backup. Attach local comic files (CBZ, CBR, PDF, or folders) using 'Add local chapters' to read offline.",
  tachibkCatalogChapterNoFilesToast:
    "Details-only chapter — attach local comic files on this page to read offline.",

  webFilterTitle: "Source Filters",
  webFilterTagsLabel: "Tags & Genres",
  webFilterTagSearchPlaceholder: "Filter tags...",
  webFilterTagHint: "1st click: Include (✓) · 2nd click: Exclude (✕) · 3rd click: Clear",
  webFilterMinChaptersLabel: "Min chapters",
  webFilterAnyOption: "Any",
  webFilterUpdatedLabel: "Updated",
  webFilterUpdated24h: "Last 24 hours",
  webFilterUpdated7d: "Last 7 days",
  webFilterUpdated30d: "Last 30 days",
  webFilterUpdated365d: "Last 1 year",
  webFilterApplyBtn: "Apply filters",
  webFilterResetBtn: "Reset",
  webFilterLoadingSchema: "Loading source filters...",
  webFilterActiveCount: (n: number) => `${n} active`,
  webFilterMoreTags: (n: number) => `+${n} more tags`,
  webFilterShowLessTags: "Show fewer",
  sourcesFilterThisSiteBtn: "Filter by Tag",
  browseJumpPagePlaceholder: "Page...",
  browseJumpGoBtn: "Go",

  sortByLabel: "Sort",
  sortDateAdded: "Date added",
  sortTitleName: "Name",
  sortDesc: "Descending",
  sortAsc: "Ascending",

  readMoreDesc: "Read more",
  showLessDesc: "Show less",
  showMoreTags: (n: number) => `+${n} more tags`,
  showLessTags: "Collapse tags",

  feedbackSectionTitle: "Bug Report & Feedback",
  feedbackSectionDesc:
    "Compose a bug report or feature suggestion and optionally attach selected diagnostic logs.",
  feedbackKindLabel: "Type",
  feedbackKindBug: "Bug Report",
  feedbackKindSuggestion: "Feedback / Idea",
  feedbackTitleLabel: "Title",
  feedbackTitlePlaceholder: "Brief summary of the bug or suggestion...",
  feedbackDescLabel: "Description",
  feedbackDescPlaceholder: "Steps to reproduce, URL pattern, or expected behavior...",
  feedbackAttachLogsLabel: "Attach Diagnostic Logs",
  feedbackAttachLogsDesc: "Choose diagnostic logs below (credentials and personal paths are hidden).",
  feedbackSelectLogsHint: "Select logs to include in report:",
  feedbackSelectAllLogs: "Select all",
  feedbackClearSelectedLogs: "Clear selection",
  feedbackSelectedCount: (n: number) => `${n} selected`,
  feedbackNoLogsAvailable: "No diagnostic logs recorded yet.",
  feedbackOpenGithubBtn: "Submit on GitHub",
  feedbackCopyMarkdownBtn: "Copy Markdown",
  feedbackSaveFileBtn: "Save .md File",
  feedbackTitleRequired: "Please enter a title for your report or feedback.",
  feedbackCopiedToast: "Report copied to clipboard in Markdown format.",
  feedbackOpenedGithubToast: (truncated: boolean) =>
    truncated
      ? "Report was long so the full Markdown was copied to clipboard — paste it into the GitHub issue form."
      : "Opened GitHub issue form with your report details.",
  feedbackSavedFileToast: (path: string) => `Saved feedback report to ${path}`,
  feedbackReportSourceShortcut: "Report issue with this source",
};

const V7_VI: V7Dictionary = {
  navSources: "Nguồn",
  sourcesPageTitle: "Nguồn truyện",
  sourcesPageSubtitle: "Tìm truyện song song trên các nguồn đã lưu hoặc duyệt trực tiếp danh mục từng nguồn",
  suppSourcesTitle: "Nguồn bổ sung",
  suppSourcesDesc:
    "Các nguồn được đánh dấu 18+ / nội dung trưởng thành hoặc được chuyển vào đây sẽ tách riêng khỏi mục Nguồn chính.",
  sourcesSearchPlaceholder: "Nhập tên truyện để tìm đa nguồn hoặc dán liên kết...",
  sourcesSearchBtn: "Tìm kiếm",
  sourcesAddBtn: "Thêm nguồn",
  sourcesFilterPlaceholder: "Lọc nguồn đã lưu...",
  sourcesEmptyTitle: "Chưa có nguồn nào được lưu",
  sourcesEmptyDesc: "Thêm URL trang truyện hoặc mở bất kỳ liên kết truyện/danh mục nào để tự động lưu nguồn.",
  sourcesSearchEmpty: "Không tìm thấy truyện phù hợp từ các nguồn đang bật.",
  sourcesAddModalTitle: "Thêm nguồn truyện mới",
  sourcesAddUrlLabel: "URL trang nguồn",
  sourcesAddUrlPlaceholder: "https://example.com",
  sourcesAddNameLabel: "Tên hiển thị (tùy chọn)",
  sourcesAddNamePlaceholder: "Tự động nhận diện từ trang nguồn",
  sourcesSaveBtn: "Lưu",
  sourcesEditModalTitle: "Sửa nguồn & Tên miền dự phòng",
  sourcesMirrorLabel: "Tên miền / URL gốc hiện tại",
  sourcesBrowseBtn: "Mở nguồn",
  sourcesEditBtn: "Sửa",
  sourcesMoveToSuppBtn: "Chuyển vào Nguồn bổ sung",
  sourcesMoveToMainBtn: "Đưa ra Nguồn chính",
  sourcesDeleteBtn: "Xóa",
  sourcesDeleteConfirm: (name: string) => `Xóa nguồn "${name}" khỏi danh sách đã lưu?`,
  sourcesEnabledLabel: "Bật tìm kiếm đa nguồn",
  sourcesDisabledBadge: "Đang tắt",
  sourcesAddedToast: (name: string, supp: boolean) =>
    supp
      ? `Đã lưu "${name}" vào Cài đặt -> Nguồn bổ sung.`
      : `Đã lưu "${name}" vào mục Nguồn.`,
  sourcesUpdatedToast: "Đã cập nhật nguồn truyện.",
  sourcesDeletedToast: "Đã xóa nguồn khỏi danh sách.",
  sourcesMovedToast: "Đã thay đổi vị trí hiển thị nguồn.",
  sourcesResultsHeading: (query: string, count: number) => `Kết quả "${query}" · ${count} truyện`,
  sourcesClearSearchBtn: "Quay lại danh sách nguồn",

  cbzDropTitle: "Nhập truyện cục bộ hoặc bản sao lưu ngoài (.tachibk)",
  cbzDropSubtitle:
    "Kéo thả tệp (.cbz, .cbr, .cb7, .cbt, .epub, .pdf), thư mục, ảnh hoặc bản sao lưu ngoài (.tachibk, .proto.gz).",
  cbzPickBtn: "Chọn tệp",
  cbzPickFolderBtn: "Thư mục",
  cbzImporting: "Đang nhập...",
  cbzImportedToast: (title: string, chapters: number) => `Đã nhập "${title}" (${chapters} chương).`,
  cbzAddChaptersBtn: "Thêm chương cục bộ",
  cbzLocalBadge: "Cục bộ",
  cbzNoSupportedFilesToast: "Không tìm thấy tệp truyện, PDF/EPUB, ảnh hoặc bản sao lưu .tachibk hợp lệ nào.",
  errEncryptedArchiveTitle: "Tệp được mã hóa hoặc đặt mật khẩu",
  errUnsupportedFormatTitle: "Định dạng tệp không được hỗ trợ",

  tachibkModalTitle: "Bản sao lưu ngoài (.tachibk)",
  tachibkMetadataNote:
    "Tệp .tachibk nhập thông tin truyện, danh mục và tiến độ đọc (tự động liên kết với truyện cục bộ trùng tên trong RtMaga), không chứa ảnh trang truyện ngoại tuyến.",
  tachibkStatTitles: "Tổng truyện",
  tachibkStatMatched: "Khớp thư viện",
  tachibkStatCategories: "Danh mục",
  tachibkStatReadChapters: "Chương đã đọc",
  tachibkOptSyncProgress: "Đồng bộ tiến độ đọc",
  tachibkOptImportCatalog: "Nhập mục chỉ có thông tin",
  tachibkOptImportCategories: "Nhập danh mục thành thẻ",
  tachibkOptImportBookmarks: "Nhập dấu trang thư viện",
  tachibkSearchPlaceholder: "Tìm tên truyện, tác giả, nguồn hoặc danh mục...",
  tachibkFilterAll: "Tất cả",
  tachibkFilterMatched: "Đã khớp",
  tachibkFilterUnmatched: "Chỉ thông tin",
  tachibkSelectVisible: "Chọn đang hiện",
  tachibkClearVisible: "Bỏ chọn",
  tachibkMatchLocalBadge: "Liên kết · Cục bộ",
  tachibkMatchLibraryBadge: "Khớp · Thư viện",
  tachibkMatchCatalogBadge: "Khớp · Danh mục",
  tachibkMetadataOnlyBadge: "Chỉ thông tin",
  tachibkSkippedHint: "Bỏ qua (tắt nhập chỉ thông tin)",
  tachibkChaptersReadProgress: (read: number, total: number) => `Đã đọc ${read}/${total}`,
  tachibkImportBtn: (count: number) => `Nhập ${count} truyện`,
  tachibkImportingBtn: "Đang nhập sao lưu...",
  tachibkImportSummary: (matched: number, catalog: number) =>
    `${matched} khớp sẵn · ${catalog} chỉ thông tin`,
  tachibkImportedToast: (linked: number, catalog: number, chaptersRead: number) =>
    `Đã nhập sao lưu: ${linked} liên kết, ${catalog} mục danh mục mới, ${chaptersRead} chương đã đồng bộ.`,
  tachibkEmptyEntries: "Không có truyện nào khớp bộ lọc trong bản sao lưu.",
  tachibkCatalogSiteBadge: "Danh mục · Chưa có tệp",
  tachibkCatalogShortBadge: "Chỉ thông tin",
  tachibkCatalogBanner:
    "Mục này chỉ lưu thông tin và tiến độ đọc từ tệp .tachibk. Nhấn 'Thêm chương cục bộ' để gắn tệp CBZ, CBR, PDF hoặc thư mục ảnh để đọc ngoại tuyến.",
  tachibkCatalogChapterNoFilesToast:
    "Chương chỉ có thông tin — hãy gắn tệp truyện cục bộ tại trang này để đọc ngoại tuyến.",

  webFilterTitle: "Bộ lọc nguồn",
  webFilterTagsLabel: "Thẻ / Thể loại",
  webFilterTagSearchPlaceholder: "Tìm nhanh thẻ...",
  webFilterTagHint: "Nhấn 1 lần: Chọn (✓) · Nhấn 2 lần: Loại trừ (✕) · Nhấn 3 lần: Bỏ chọn",
  webFilterMinChaptersLabel: "Số chương tối thiểu",
  webFilterAnyOption: "Tất cả",
  webFilterUpdatedLabel: "Ngày cập nhật",
  webFilterUpdated24h: "24 giờ qua",
  webFilterUpdated7d: "7 ngày qua",
  webFilterUpdated30d: "30 ngày qua",
  webFilterUpdated365d: "1 năm qua",
  webFilterApplyBtn: "Áp dụng bộ lọc",
  webFilterResetBtn: "Đặt lại",
  webFilterLoadingSchema: "Đang tải bộ lọc của nguồn...",
  webFilterActiveCount: (n: number) => `Đang lọc ${n}`,
  webFilterMoreTags: (n: number) => `+${n} thẻ nữa`,
  webFilterShowLessTags: "Thu gọn",
  sourcesFilterThisSiteBtn: "Lọc theo thẻ",
  browseJumpPagePlaceholder: "Trang...",
  browseJumpGoBtn: "Đi",

  sortByLabel: "Sắp xếp",
  sortDateAdded: "Ngày thêm vào",
  sortTitleName: "Tên",
  sortDesc: "Giảm dần",
  sortAsc: "Tăng dần",

  readMoreDesc: "Xem thêm",
  showLessDesc: "Thu gọn",
  showMoreTags: (n: number) => `+${n} thẻ nữa`,
  showLessTags: "Thu gọn thẻ",

  feedbackSectionTitle: "Báo lỗi & Góp ý",
  feedbackSectionDesc:
    "Soạn báo lỗi hoặc góp ý tính năng và tùy chọn đính kèm nhật ký chẩn đoán cụ thể.",
  feedbackKindLabel: "Loại phản hồi",
  feedbackKindBug: "Báo lỗi",
  feedbackKindSuggestion: "Góp ý",
  feedbackTitleLabel: "Tiêu đề",
  feedbackTitlePlaceholder: "Tóm tắt ngắn gọn lỗi gặp phải hoặc đề xuất của bạn...",
  feedbackDescLabel: "Mô tả chi tiết",
  feedbackDescPlaceholder: "Các bước tái hiện lỗi, hành vi mong muốn hoặc liên kết trang gặp sự cố...",
  feedbackAttachLogsLabel: "Đính kèm nhật ký chẩn đoán",
  feedbackAttachLogsDesc: "Chọn từng mục nhật ký bên dưới (mật khẩu và đường dẫn cá nhân đã được ẩn).",
  feedbackSelectLogsHint: "Chọn các mục nhật ký muốn gửi kèm:",
  feedbackSelectAllLogs: "Chọn tất cả",
  feedbackClearSelectedLogs: "Bỏ chọn",
  feedbackSelectedCount: (n: number) => `Đã chọn ${n}`,
  feedbackNoLogsAvailable: "Chưa có nhật ký chẩn đoán nào được ghi nhận.",
  feedbackOpenGithubBtn: "Gửi báo lỗi lên GitHub",
  feedbackCopyMarkdownBtn: "Sao chép Markdown",
  feedbackSaveFileBtn: "Lưu tệp .md",
  feedbackTitleRequired: "Vui lòng nhập tiêu đề lỗi hoặc góp ý.",
  feedbackCopiedToast: "Đã sao chép báo cáo Markdown vào bộ nhớ tạm (đã ẩn thông tin nhạy cảm).",
  feedbackOpenedGithubToast: (truncated: boolean) =>
    truncated
      ? "Báo cáo khá dài nên đã tự động sao chép toàn bộ vào bộ nhớ tạm — bạn chỉ cần dán vào biểu mẫu báo lỗi trên GitHub."
      : "Đã mở biểu mẫu báo lỗi GitHub với nội dung soạn sẵn.",
  feedbackSavedFileToast: (path: string) => `Đã lưu báo cáo vào ${path}`,
  feedbackReportSourceShortcut: "Báo lỗi nguồn này",
};

const V7_DICTIONARIES: Record<Language, V7Dictionary> = {
  en: V7_EN,
  vi: V7_VI,
  ...V7_EXTRA_LOCALES,
};

export interface V9Dictionary {
  rtmagaBackupTitle: string;
  rtmagaBackupDesc: string;
  rtmagaBackupBlockManga: string;
  rtmagaBackupBlockMangaDesc: string;
  rtmagaBackupBlockTrackers: string;
  rtmagaBackupBlockTrackersDesc: string;
  rtmagaBackupBlockPrefs: string;
  rtmagaBackupBlockPrefsDesc: string;
  rtmagaBackupExportBtn: string;
  rtmagaBackupExportingBtn: string;
  rtmagaBackupImportBtn: string;
  rtmagaBackupImportingBtn: string;
  rtmagaBackupSelectBlockWarn: string;
  rtmagaBackupExportedToast: (fileName: string, sizeLabel: string) => string;
  rtmagaBackupPreviewTitle: string;
  rtmagaBackupChecksumVerified: string;
  rtmagaBackupCreatedAtLabel: string;
  rtmagaBackupDeviceLabel: string;
  rtmagaBackupArchiveSizeLabel: string;
  rtmagaBackupModeHeading: string;
  rtmagaBackupModeSmartMerge: string;
  rtmagaBackupModeSmartMergeDesc: string;
  rtmagaBackupModeOverwrite: string;
  rtmagaBackupModeOverwriteDesc: string;
  rtmagaBackupOverwriteWarning: string;
  rtmagaBackupConfirmImportBtn: string;
  rtmagaBackupImportedToast: (added: number, merged: number, chapters: number) => string;
  rtmagaBackupStatManga: string;
  rtmagaBackupStatChapters: string;
  rtmagaBackupStatSources: string;
  rtmagaBackupStatPrefsIncluded: string;
  rtmagaBackupStatPrefsOmitted: string;

  readerImgActionTitle: (pageNum: number) => string;
  readerImgDownloadBtn: string;
  readerImgDownloadDesc: string;
  readerImgSetCoverBtn: string;
  readerImgSetCoverDesc: string;
  readerImgDownloadingToast: string;
  readerImgSavedToast: (location: string) => string;
  readerImgCoverUpdatedToast: string;

  mangaTitleSearchInSources: string;
  mangaTitleCopyTitle: string;
  mangaTitleCopiedToast: string;
  mangaTitleMenuHint: string;
  mangaOpenExternalSourceTooltip: string;
}

const V9_EN: V9Dictionary = {
  rtmagaBackupTitle: "RtMaga Backup (.rtmaga)",
  rtmagaBackupDesc:
    "Fast compressed, integrity-verified snapshots of your library, reading progress, sources, and settings (credentials excluded).",
  rtmagaBackupBlockManga: "Library & Reading Progress",
  rtmagaBackupBlockMangaDesc: "Manga details, bookmarks, and saved chapter progress",
  rtmagaBackupBlockTrackers: "Saved Sources & Trackers",
  rtmagaBackupBlockTrackersDesc: "Configured sites, mirror URLs, and visibility rules",
  rtmagaBackupBlockPrefs: "App & Reader Preferences",
  rtmagaBackupBlockPrefsDesc: "Theme, reader layouts, and network settings (credentials excluded)",
  rtmagaBackupExportBtn: "Export .rtmaga",
  rtmagaBackupExportingBtn: "Exporting…",
  rtmagaBackupImportBtn: "Import .rtmaga",
  rtmagaBackupImportingBtn: "Importing…",
  rtmagaBackupSelectBlockWarn: "Select at least one section to export.",
  rtmagaBackupExportedToast: (fileName: string, sizeLabel: string) =>
    `Backup saved: ${fileName} (${sizeLabel})`,
  rtmagaBackupPreviewTitle: "Restore .rtmaga Backup",
  rtmagaBackupChecksumVerified: "Integrity Verified",
  rtmagaBackupCreatedAtLabel: "Created",
  rtmagaBackupDeviceLabel: "Device",
  rtmagaBackupArchiveSizeLabel: "Archive Size",
  rtmagaBackupModeHeading: "Restore Mode",
  rtmagaBackupModeSmartMerge: "Smart Merge (Recommended)",
  rtmagaBackupModeSmartMergeDesc:
    "Matches titles by source & URL, keeps all read flags, and preserves the furthest page read.",
  rtmagaBackupModeOverwrite: "Overwrite",
  rtmagaBackupModeOverwriteDesc:
    "Replaces existing records in the included backup sections.",
  rtmagaBackupOverwriteWarning:
    "Overwrite replaces existing library or source entries in the selected backup sections safely in one step.",
  rtmagaBackupConfirmImportBtn: "Restore Backup",
  rtmagaBackupImportedToast: (added: number, merged: number, chapters: number) =>
    `Backup restored: ${added} added, ${merged} merged, ${chapters} chapters synced.`,
  rtmagaBackupStatManga: "Titles",
  rtmagaBackupStatChapters: "Saved Chapters",
  rtmagaBackupStatSources: "Sources",
  rtmagaBackupStatPrefsIncluded: "Settings Included",
  rtmagaBackupStatPrefsOmitted: "Settings Not Included",

  readerImgActionTitle: (pageNum: number) => `Page ${pageNum} Actions`,
  readerImgDownloadBtn: "Download Image",
  readerImgDownloadDesc: "Save directly to Gallery / Pictures without re-fetching",
  readerImgSetCoverBtn: "Set as Manga Cover",
  readerImgSetCoverDesc: "Use this page as the cover across your library",
  readerImgDownloadingToast: "Saving image…",
  readerImgSavedToast: (location: string) => `Image saved to ${location}`,
  readerImgCoverUpdatedToast: "Manga cover updated",

  mangaTitleSearchInSources: "Search in Sources",
  mangaTitleCopyTitle: "Copy Title",
  mangaTitleCopiedToast: "Title copied to clipboard",
  mangaTitleMenuHint: "Tap title to search in sources or copy",
  mangaOpenExternalSourceTooltip: "Open original source in external browser",
};

const V9_VI: V9Dictionary = {
  rtmagaBackupTitle: "Sao lưu RtMaga (.rtmaga)",
  rtmagaBackupDesc:
    "Bản sao lưu nén gọn, có kiểm tra toàn vẹn cho thư viện, tiến độ đọc, nguồn và cài đặt (không lưu thông tin đăng nhập).",
  rtmagaBackupBlockManga: "Thư viện & Tiến độ đọc",
  rtmagaBackupBlockMangaDesc: "Thông tin truyện, dấu trang và tiến độ các chương đã đọc",
  rtmagaBackupBlockTrackers: "Nguồn đã lưu & Theo dõi",
  rtmagaBackupBlockTrackersDesc: "Danh sách nguồn truyện, tên miền dự phòng và chế độ hiển thị",
  rtmagaBackupBlockPrefs: "Cài đặt ứng dụng & Trình đọc",
  rtmagaBackupBlockPrefsDesc: "Giao diện, bố cục đọc và cấu hình mạng (không xuất thông tin đăng nhập)",
  rtmagaBackupExportBtn: "Xuất .rtmaga",
  rtmagaBackupExportingBtn: "Đang xuất…",
  rtmagaBackupImportBtn: "Nhập .rtmaga",
  rtmagaBackupImportingBtn: "Đang nhập…",
  rtmagaBackupSelectBlockWarn: "Vui lòng chọn ít nhất một mục để sao lưu.",
  rtmagaBackupExportedToast: (fileName: string, sizeLabel: string) =>
    `Đã xuất sao lưu: ${fileName} (${sizeLabel})`,
  rtmagaBackupPreviewTitle: "Khôi phục sao lưu .rtmaga",
  rtmagaBackupChecksumVerified: "Đã xác thực toàn vẹn",
  rtmagaBackupCreatedAtLabel: "Thời gian tạo",
  rtmagaBackupDeviceLabel: "Thiết bị",
  rtmagaBackupArchiveSizeLabel: "Dung lượng tệp",
  rtmagaBackupModeHeading: "Chế độ khôi phục",
  rtmagaBackupModeSmartMerge: "Gộp thông minh (Khuyên dùng)",
  rtmagaBackupModeSmartMergeDesc:
    "Khớp truyện theo nguồn và URL, giữ nguyên trạng thái đã đọc và trang đọc xa nhất.",
  rtmagaBackupModeOverwrite: "Ghi đè toàn bộ",
  rtmagaBackupModeOverwriteDesc:
    "Thay thế toàn bộ dữ liệu hiện có trong các mục sao lưu tương ứng.",
  rtmagaBackupOverwriteWarning:
    "Ghi đè sẽ xóa và thay thế các mục hiện có thuộc phần dữ liệu đã chọn trong một lần khôi phục an toàn.",
  rtmagaBackupConfirmImportBtn: "Khôi phục ngay",
  rtmagaBackupImportedToast: (added: number, merged: number, chapters: number) =>
    `Đã khôi phục: ${added} truyện mới, ${merged} truyện gộp, ${chapters} chương đồng bộ.`,
  rtmagaBackupStatManga: "Truyện",
  rtmagaBackupStatChapters: "Chương đã lưu",
  rtmagaBackupStatSources: "Nguồn",
  rtmagaBackupStatPrefsIncluded: "Có cài đặt",
  rtmagaBackupStatPrefsOmitted: "Không có cài đặt",

  readerImgActionTitle: (pageNum: number) => `Tùy chọn Trang ${pageNum}`,
  readerImgDownloadBtn: "Tải ảnh xuống",
  readerImgDownloadDesc: "Lưu trực tiếp vào Thư viện ảnh từ bộ nhớ đệm",
  readerImgSetCoverBtn: "Đặt làm ảnh bìa",
  readerImgSetCoverDesc: "Dùng trang này làm ảnh bìa truyện trong thư viện",
  readerImgDownloadingToast: "Đang lưu ảnh…",
  readerImgSavedToast: (location: string) => `Đã lưu ảnh tại ${location}`,
  readerImgCoverUpdatedToast: "Đã cập nhật ảnh bìa truyện",

  mangaTitleSearchInSources: "Tìm trong Nguồn",
  mangaTitleCopyTitle: "Sao chép tên truyện",
  mangaTitleCopiedToast: "Đã sao chép tên truyện vào bộ nhớ tạm",
  mangaTitleMenuHint: "Nhấn vào tên truyện để tìm trong nguồn hoặc sao chép",
  mangaOpenExternalSourceTooltip: "Mở liên kết nguồn gốc bằng trình duyệt ngoài",
};

const V9_DICTIONARIES: Record<Language, V9Dictionary> = {
  en: V9_EN,
  vi: V9_VI,
  ...V9_EXTRA_LOCALES,
};

export interface V10Dictionary {
  randomMangaTrigger: string;
  randomMangaTitle: string;
  randomMangaSubtitle: string;
  randomMangaSpinBtn: string;
  randomMangaSpinningBtn: string;
  randomMangaPickingLabel: string;
  randomMangaPickingSub: string;
  randomMangaReadNowBtn: string;
  randomMangaViewDetailsBtn: string;
  randomMangaScopeAll: string;
  randomMangaScopeBookmarks: string;
  randomMangaGenreAll: string;
  randomMangaGenreFilterLabel: string;
  randomMangaReshufflePool: string;
  randomMangaPoolBadge: (poolSize: number, totalSize: number) => string;
  randomMangaEmptyTitle: string;
  randomMangaEmptyDesc: string;
  randomMangaNoSummary: string;
  randomMangaGestureHint: string;
  randomMangaClickCenterHint: string;
  randomMangaStatusOngoing: string;
}

const V10_EN: V10Dictionary = {
  randomMangaTrigger: "Random Manga",
  randomMangaTitle: "Random Manga",
  randomMangaSubtitle: "Spin the 3D deck to pick your next read",
  randomMangaSpinBtn: "Random manga",
  randomMangaSpinningBtn: "Spinning…",
  randomMangaPickingLabel: "Picking a manga…",
  randomMangaPickingSub: "Shuffling through your library",
  randomMangaReadNowBtn: "Read now",
  randomMangaViewDetailsBtn: "View details",
  randomMangaScopeAll: "All library",
  randomMangaScopeBookmarks: "Bookmarks",
  randomMangaGenreAll: "All genres",
  randomMangaGenreFilterLabel: "Genre",
  randomMangaReshufflePool: "New deck",
  randomMangaPoolBadge: (poolSize: number, totalSize: number) =>
    poolSize < totalSize ? `${poolSize} / ${totalSize} in deck` : `${totalSize} titles`,
  randomMangaEmptyTitle: "No manga available to spin",
  randomMangaEmptyDesc: "Add a manga to your library or clear the genre filter to try again.",
  randomMangaNoSummary: "Open details to load full synopsis and chapter list.",
  randomMangaGestureHint: "Drag, scroll, or use ← → keys",
  randomMangaClickCenterHint: "Tap center cover to open details",
  randomMangaStatusOngoing: "Reading",
};

const V10_VI: V10Dictionary = {
  randomMangaTrigger: "Truyện ngẫu nhiên",
  randomMangaTitle: "Truyện ngẫu nhiên",
  randomMangaSubtitle: "Quay vòng 3D để chọn bộ truyện đọc tiếp",
  randomMangaSpinBtn: "Chọn ngẫu nhiên",
  randomMangaSpinningBtn: "Đang quay…",
  randomMangaPickingLabel: "Đang chọn truyện…",
  randomMangaPickingSub: "Đang xáo trộn thư viện của bạn",
  randomMangaReadNowBtn: "Đọc ngay",
  randomMangaViewDetailsBtn: "Xem chi tiết",
  randomMangaScopeAll: "Tất cả thư viện",
  randomMangaScopeBookmarks: "Đánh dấu",
  randomMangaGenreAll: "Tất cả thể loại",
  randomMangaGenreFilterLabel: "Thể loại",
  randomMangaReshufflePool: "Đổi bộ bài",
  randomMangaPoolBadge: (poolSize: number, totalSize: number) =>
    poolSize < totalSize ? `${poolSize} / ${totalSize} truyện` : `${totalSize} truyện`,
  randomMangaEmptyTitle: "Chưa có truyện để quay",
  randomMangaEmptyDesc: "Vui lòng thêm truyện vào thư viện hoặc đổi bộ lọc thể loại để thử lại.",
  randomMangaNoSummary: "Mở chi tiết truyện để xem tóm tắt đầy đủ và danh sách chương.",
  randomMangaGestureHint: "Vuốt, cuộn chuột hoặc nhấn phím ← →",
  randomMangaClickCenterHint: "Chạm bìa giữa để mở chi tiết",
  randomMangaStatusOngoing: "Đang đọc",
};

const V10_DICTIONARIES: Record<Language, V10Dictionary> = {
  en: V10_EN,
  vi: V10_VI,
  ...V10_EXTRA_LOCALES,
};

interface V11Dictionary {
  settingsTabAccessibility: string;
  a11yOneHandedTitle: string;
  a11yOneHandedDefault: string;
  a11yOneHandedLeft: string;
  a11yOneHandedRight: string;
  a11yBubbleZoomTitle: string;
  a11yAiTranslateTitle: string;
  a11yTranslationEngineTitle: string;
  a11yGgTranslateToggleTitle: string;
  a11yLocalAiTranslateToggleTitle: string;
  a11yOcrEngineTitle: string;
  a11yTranslationToggleDescGg: string;
  a11yTranslationToggleDescLocalFallback: string;
  a11yTranslationToggleDescLocalReady: string;
  a11yAiToolsTitle: string;
  aiEngineGgLabel: string;
  aiEngineGgDesc: string;
  aiEngineLocalLabel: string;
  aiEngineCloudLabel: string;
  aiEngineLocalDesc: string;
  aiPillGgBadge: string;
  aiPillLocalBadge: string;
  aiPillGgFallbackBadge: string;
  aiPillContextBadge: string;
  aiStatusActiveEngine: (engine: string) => string;
  aiStatusOcrReady: string;
  aiStatusUnavailable: string;
  aiStatusOcrMissing: string;
  aiStatusLocalModelReady: string;
  aiStatusLocalModelMissing: string;
  aiResumeTranslation: string;
  aiMainContextLabel: string;
  aiMainContextPlaceholder: string;
  aiRescanContext: string;
  aiNewCharPromptToggle: string;
  aiSaveAndRetranslate: string;
  aiRetranslatePageBtn: string;
  aiNewCharPrompt: string;
  aiNewCharAdd: string;
  aiNewCharEdit: string;
  aiNewCharNamePlaceholder: string;
  aiNewCharPronounsPlaceholder: string;
  a11yModelSectionTitle: string;
  a11yModelLiteTitle: string;
  a11yModelLiteBadge: string;
  a11yModelTier2Title: string;
  a11yModelTier2Badge: string;
  a11yStatusReady: string;
  a11yStatusNotDownloaded: string;
  a11yStatusDownloading: string;
  a11yStatusVerifying: string;
  a11yStatusPaused: string;
  a11yDownloadBtn: string;
  a11yPauseDownloadBtn: string;
  a11yResumeDownloadBtn: string;
  a11yStopDownloadBtn: string;
  a11yCancelDownloadBtn: string;
  a11yDeleteModelBtn: string;
  a11yShortcutLabel: string;
  a11yFirstUseTitle: string;
  a11yFirstUseBody: string;
  a11yFirstUseUseLite: string;
  a11yFirstUseDownloadTier2: string;
  a11yConfirmDeleteTitle: string;
  a11yDownloadCompleteToast: string;
  a11yDownloadPausedToast: string;
  a11yDownloadCancelledToast: string;
  a11yModelDeletedToast: string;
  a11yTranslatingStatus: string;
  a11yDetectingBubblesStatus: string;
  a11yBubbleResetZoom: string;
  a11yAutoMangaBadge: string;
  a11yToastMangaDetected: string;
  a11yTargetLangTitle: string;
  a11yTargetLangAuto: string;
  a11yNmtPacksTitle: string;
  a11yNmtPromptTitle: string;
  a11yNmtPromptBody: (packs: string, size: string) => string;
  a11yNmtDownloadNowBtn: string;
  a11yNmtPackReadyToast: string;
  a11yNmtPackDeletedToast: string;
  a11yTier2Unsupported: string;
  a11yPeekOriginalLabel: string;
  a11yRetryTranslateBtn: string;
  a11yErrorStatus: string;
  a11yMissingPackStatus: string;
  importMangaBtn: string;
  importFilesOption: string;
  importFolderOption: string;
  viewOriginalCover: string;
  loadingOriginalCover: string;
  sourcesSearchProgress: (done: number, total: number) => string;
}

const V11_EN: V11Dictionary = {
  settingsTabAccessibility: "Accessibility",
  a11yOneHandedTitle: "One-Handed Mode",
  a11yOneHandedDefault: "Default",
  a11yOneHandedLeft: "Left",
  a11yOneHandedRight: "Right",
  a11yBubbleZoomTitle: "Bubble Auto-Zoom",
  a11yAiTranslateTitle: "Translation Overlay",
  a11yTranslationEngineTitle: "Translation Engine",
  a11yGgTranslateToggleTitle: "Quick Translate Overlay",
  a11yLocalAiTranslateToggleTitle: "Local AI Translation Overlay",
  a11yOcrEngineTitle: "PP-OCRv6 Text Recognition (Built-in)",
  a11yTranslationToggleDescGg:
    "Uses built-in OCR and Quick Translate immediately with no extra download.",
  a11yTranslationToggleDescLocalFallback:
    "Local AI model is not downloaded yet — automatically using Quick Translate.",
  a11yTranslationToggleDescLocalReady:
    "Translates speech bubbles on-device using Qwen3-VL-2B with series context.",
  a11yAiToolsTitle: "AI Reader",
  aiEngineGgLabel: "Quick Translate",
  aiEngineGgDesc: "Fast · Light",
  aiEngineLocalLabel: "Local AI",
  aiEngineCloudLabel: "Cloud AI",
  aiEngineLocalDesc: "Context",
  aiPillGgBadge: "Quick Translate",
  aiPillLocalBadge: "Local AI",
  aiPillGgFallbackBadge: "Quick Translate (Auto)",
  aiPillContextBadge: "AI Context",
  aiStatusActiveEngine: (engine) => `Running: ${engine}`,
  aiStatusOcrReady: "OCR: Ready",
  aiStatusUnavailable: "Status unavailable",
  aiStatusOcrMissing: "OCR: Missing",
  aiStatusLocalModelReady: "Local AI: Ready",
  aiStatusLocalModelMissing: "Local AI: Not downloaded",
  aiResumeTranslation: "Resume translation",
  aiMainContextLabel: "Series Context",
  aiMainContextPlaceholder: "Genre, tone, setting, or character pronouns...",
  aiRescanContext: "Re-scan",
  aiNewCharPromptToggle: "New Character Prompt",
  aiSaveAndRetranslate: "Save & Re-translate Page",
  aiRetranslatePageBtn: "Re-translate page",
  aiNewCharPrompt: "New character: {name} ({pronouns}). Add to series context?",
  aiNewCharAdd: "Add",
  aiNewCharEdit: "Edit",
  aiNewCharNamePlaceholder: "Character name",
  aiNewCharPronounsPlaceholder: "Pronouns (e.g. he/him)",
  a11yModelSectionTitle: "Translation Model",
  a11yModelLiteTitle: "Lite (Built-in)",
  a11yModelLiteBadge: "Lite",
  a11yModelTier2Title: "Hy-MT3 1.8B (Offline AI)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "Ready",
  a11yStatusNotDownloaded: "Not Downloaded",
  a11yStatusDownloading: "Downloading",
  a11yStatusVerifying: "Verifying",
  a11yStatusPaused: "Paused",
  a11yDownloadBtn: "Download",
  a11yPauseDownloadBtn: "Pause",
  a11yResumeDownloadBtn: "Resume",
  a11yStopDownloadBtn: "Stop",
  a11yCancelDownloadBtn: "Cancel",
  a11yDeleteModelBtn: "Delete",
  a11yShortcutLabel: "Accessibility & AI",
  a11yFirstUseTitle: "Translation Overlay",
  a11yFirstUseBody: "Use Quick Translate immediately, or download Qwen3-VL-2B for context-aware local AI translation.",
  a11yFirstUseUseLite: "Use Quick Translate (Instant)",
  a11yFirstUseDownloadTier2: "Download Qwen3-VL-2B",
  a11yConfirmDeleteTitle: "Delete Qwen3-VL-2B?",
  a11yDownloadCompleteToast: "Qwen3-VL-2B ready",
  a11yDownloadPausedToast: "Download paused",
  a11yDownloadCancelledToast: "Download cancelled",
  a11yModelDeletedToast: "Qwen3-VL-2B deleted",
  a11yTranslatingStatus: "Translating…",
  a11yDetectingBubblesStatus: "Detecting bubbles…",
  a11yBubbleResetZoom: "Reset zoom",
  a11yAutoMangaBadge: "Manga",
  a11yToastMangaDetected: "Manga layout applied",
  a11yTargetLangTitle: "Target Language",
  a11yTargetLangAuto: "Follow App Language",
  a11yNmtPacksTitle: "Offline Language Packs",
  a11yNmtPromptTitle: "Download Offline Language Pack",
  a11yNmtPromptBody: (packs, size) =>
    `Download ${packs} (${size}) to translate this page completely offline?`,
  a11yNmtDownloadNowBtn: "Download Now",
  a11yNmtPackReadyToast: "Language pack ready",
  a11yNmtPackDeletedToast: "Language pack deleted",
  a11yTier2Unsupported: "Unavailable on this build",
  a11yPeekOriginalLabel: "Peek original",
  a11yRetryTranslateBtn: "Retry",
  a11yErrorStatus: "Translation error",
  a11yMissingPackStatus: "Download pack",
  importMangaBtn: "Import Manga",
  importFilesOption: "Files",
  importFolderOption: "Folder",
  viewOriginalCover: "View original cover",
  loadingOriginalCover: "Loading full resolution…",
  sourcesSearchProgress: (done, total) => `${done}/${total} sources`,
};

const V11_VI: V11Dictionary = {
  settingsTabAccessibility: "Trợ năng",
  a11yOneHandedTitle: "Chế độ một tay",
  a11yOneHandedDefault: "Mặc định",
  a11yOneHandedLeft: "Trái",
  a11yOneHandedRight: "Phải",
  a11yBubbleZoomTitle: "Phóng to khung thoại",
  a11yAiTranslateTitle: "Lớp dịch trang truyện",
  a11yTranslationEngineTitle: "Công cụ dịch",
  a11yGgTranslateToggleTitle: "Bật lớp dịch nhanh",
  a11yLocalAiTranslateToggleTitle: "Bật lớp dịch AI cục bộ",
  a11yOcrEngineTitle: "Nhận diện chữ PP-OCRv6 (Tích hợp sẵn)",
  a11yTranslationToggleDescGg:
    "Sử dụng nhận diện chữ tích hợp sẵn và Dịch nhanh ngay lập tức, không cần tải thêm mô hình.",
  a11yTranslationToggleDescLocalFallback:
    "Chưa tải mô hình AI cục bộ — tự động chuyển sang Dịch nhanh.",
  a11yTranslationToggleDescLocalReady:
    "Dịch khung thoại trực tiếp trên thiết bị bằng Qwen3-VL-2B kèm ngữ cảnh bộ truyện.",
  a11yAiToolsTitle: "Công cụ dịch AI",
  aiEngineGgLabel: "Dịch nhanh",
  aiEngineGgDesc: "Nhanh · Nhẹ",
  aiEngineLocalLabel: "AI cục bộ",
  aiEngineCloudLabel: "AI đám mây",
  aiEngineLocalDesc: "Ngữ cảnh",
  aiPillGgBadge: "Dịch nhanh",
  aiPillLocalBadge: "AI cục bộ",
  aiPillGgFallbackBadge: "Dịch nhanh (Tự động)",
  aiPillContextBadge: "Ngữ cảnh AI",
  aiStatusActiveEngine: (engine) => `Đang chạy: ${engine}`,
  aiStatusOcrReady: "OCR: Sẵn sàng",
  aiStatusUnavailable: "Không thể kiểm tra trạng thái",
  aiStatusOcrMissing: "OCR: Thiếu gói nhận diện",
  aiStatusLocalModelReady: "AI cục bộ: Sẵn sàng",
  aiStatusLocalModelMissing: "AI cục bộ: Chưa tải",
  aiResumeTranslation: "Tiếp tục dịch",
  aiMainContextLabel: "Ngữ cảnh bộ truyện",
  aiMainContextPlaceholder: "Thể loại, giọng văn, bối cảnh hoặc xưng hô nhân vật...",
  aiRescanContext: "Quét lại",
  aiNewCharPromptToggle: "Hỏi nhân vật mới",
  aiSaveAndRetranslate: "Lưu & Dịch lại trang",
  aiRetranslatePageBtn: "Dịch lại trang",
  aiNewCharPrompt: "Nhân vật mới: {name} ({pronouns}). Thêm vào ngữ cảnh?",
  aiNewCharAdd: "Thêm",
  aiNewCharEdit: "Sửa",
  aiNewCharNamePlaceholder: "Tên nhân vật",
  aiNewCharPronounsPlaceholder: "Xưng hô (vd: anh/em)",
  a11yModelSectionTitle: "Mô hình dịch thuật",
  a11yModelLiteTitle: "Gọn nhẹ (Tích hợp sẵn)",
  a11yModelLiteBadge: "Gọn nhẹ",
  a11yModelTier2Title: "Hy-MT3 1.8B (AI cục bộ)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "Sẵn sàng",
  a11yStatusNotDownloaded: "Chưa tải",
  a11yStatusDownloading: "Đang tải",
  a11yStatusVerifying: "Đang xác minh",
  a11yStatusPaused: "Đã tạm dừng",
  a11yDownloadBtn: "Tải xuống",
  a11yPauseDownloadBtn: "Tạm dừng",
  a11yResumeDownloadBtn: "Tiếp tục",
  a11yStopDownloadBtn: "Dừng hẳn",
  a11yCancelDownloadBtn: "Hủy",
  a11yDeleteModelBtn: "Xóa",
  a11yShortcutLabel: "Trợ năng & AI",
  a11yFirstUseTitle: "Lớp dịch trang truyện",
  a11yFirstUseBody: "Dùng ngay Dịch nhanh không cần tải thêm, hoặc tải Qwen3-VL-2B để dịch AI cục bộ theo ngữ cảnh.",
  a11yFirstUseUseLite: "Dùng Dịch nhanh ngay",
  a11yFirstUseDownloadTier2: "Tải Qwen3-VL-2B",
  a11yConfirmDeleteTitle: "Xóa mô hình Qwen3-VL-2B?",
  a11yDownloadCompleteToast: "Qwen3-VL-2B đã sẵn sàng",
  a11yDownloadPausedToast: "Đã tạm dừng tải xuống",
  a11yDownloadCancelledToast: "Đã hủy tải xuống",
  a11yModelDeletedToast: "Đã xóa Qwen3-VL-2B",
  a11yTranslatingStatus: "Đang dịch…",
  a11yDetectingBubblesStatus: "Đang nhận diện khung thoại…",
  a11yBubbleResetZoom: "Đặt lại thu phóng",
  a11yAutoMangaBadge: "Manga",
  a11yToastMangaDetected: "Đã áp dụng bố cục Manga",
  a11yTargetLangTitle: "Ngôn ngữ đích",
  a11yTargetLangAuto: "Theo ngôn ngữ ứng dụng",
  a11yNmtPacksTitle: "Gói ngôn ngữ ngoại tuyến",
  a11yNmtPromptTitle: "Tải gói ngôn ngữ ngoại tuyến",
  a11yNmtPromptBody: (packs, size) =>
    `Tải ${packs} (${size}) để dịch trang này hoàn toàn ngoại tuyến?`,
  a11yNmtDownloadNowBtn: "Tải ngay",
  a11yNmtPackReadyToast: "Gói ngôn ngữ đã sẵn sàng",
  a11yNmtPackDeletedToast: "Đã xóa gói ngôn ngữ",
  a11yTier2Unsupported: "Không khả dụng trên bản dựng này",
  a11yPeekOriginalLabel: "Xem bản gốc",
  a11yRetryTranslateBtn: "Thử lại",
  a11yErrorStatus: "Lỗi dịch",
  a11yMissingPackStatus: "Thiếu gói dịch",
  importMangaBtn: "Nhập truyện",
  importFilesOption: "Tệp",
  importFolderOption: "Thư mục",
  viewOriginalCover: "Xem ảnh bìa gốc",
  loadingOriginalCover: "Đang tải ảnh gốc…",
  sourcesSearchProgress: (done, total) => `${done}/${total} nguồn`,
};

const V11_ZH: V11Dictionary = {
  settingsTabAccessibility: "无障碍",
  a11yOneHandedTitle: "单手模式",
  a11yOneHandedDefault: "默认",
  a11yOneHandedLeft: "左手",
  a11yOneHandedRight: "右手",
  a11yBubbleZoomTitle: "气泡自动缩放",
  a11yAiTranslateTitle: "翻译叠加层",
  a11yTranslationEngineTitle: "翻译引擎",
  a11yGgTranslateToggleTitle: "开启 GG 翻译",
  a11yLocalAiTranslateToggleTitle: "开启本地 AI 翻译",
  a11yOcrEngineTitle: "PP-OCRv6 文字识别（内置）",
  a11yTranslationToggleDescGg: "立即使用内置 OCR 与 GG 翻译，无需下载额外模型。",
  a11yTranslationToggleDescLocalFallback: "尚未下载本地 AI 模型，将自动回退至 GG 翻译（回退）。",
  a11yTranslationToggleDescLocalReady: "在本地设备使用 Qwen3-VL-2B 结合作品上下文翻译气泡。",
  a11yAiToolsTitle: "AI 阅读助手",
  aiEngineGgLabel: "GG 翻译",
  aiEngineGgDesc: "快速 · 轻量",
  aiEngineLocalLabel: "本地 AI",
  aiEngineCloudLabel: "云端 AI",
  aiEngineLocalDesc: "上下文",
  aiPillGgBadge: "GG Translate",
  aiPillLocalBadge: "本地 AI",
  aiPillGgFallbackBadge: "GG Translate (回退)",
  aiPillContextBadge: "AI 上下文",
  aiStatusActiveEngine: (engine) => `当前引擎：${engine}`,
  aiStatusOcrReady: "OCR：就绪",
  aiStatusUnavailable: "状态不可用",
  aiStatusOcrMissing: "OCR：缺失",
  aiStatusLocalModelReady: "本地 AI：就绪",
  aiStatusLocalModelMissing: "本地 AI：未下载",
  aiResumeTranslation: "继续翻译",
  aiMainContextLabel: "作品上下文",
  aiMainContextPlaceholder: "题材、语气、设定或角色称呼...",
  aiRescanContext: "重新扫描",
  aiNewCharPromptToggle: "新角色提示",
  aiSaveAndRetranslate: "保存并重译当前页",
  aiRetranslatePageBtn: "重译当前页",
  aiNewCharPrompt: "发现新角色：{name}（{pronouns}）。是否添加到作品上下文？",
  aiNewCharAdd: "添加",
  aiNewCharEdit: "编辑",
  aiNewCharNamePlaceholder: "角色名称",
  aiNewCharPronounsPlaceholder: "人称代词",
  a11yModelSectionTitle: "翻译模型",
  a11yModelLiteTitle: "Lite（内置）",
  a11yModelLiteBadge: "Lite",
  a11yModelTier2Title: "Hy-MT3 1.8B（本地 AI）",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "已就绪",
  a11yStatusNotDownloaded: "未下载",
  a11yStatusDownloading: "下载中",
  a11yStatusVerifying: "校验中",
  a11yStatusPaused: "已暂停",
  a11yDownloadBtn: "下载",
  a11yPauseDownloadBtn: "暂停",
  a11yResumeDownloadBtn: "继续",
  a11yStopDownloadBtn: "彻底停止",
  a11yCancelDownloadBtn: "取消",
  a11yDeleteModelBtn: "删除",
  a11yShortcutLabel: "无障碍与 AI",
  a11yFirstUseTitle: "AI 翻译叠加层",
  a11yFirstUseBody: "可立即使用内置 Lite 模型，或下载 Qwen3-VL-2B 获得更高精度。",
  a11yFirstUseUseLite: "使用 Lite（内置）",
  a11yFirstUseDownloadTier2: "下载 Qwen3-VL-2B",
  a11yConfirmDeleteTitle: "删除 Qwen3-VL-2B？",
  a11yDownloadCompleteToast: "Qwen3-VL-2B 已就绪",
  a11yDownloadPausedToast: "已暂停下载",
  a11yDownloadCancelledToast: "已取消下载",
  a11yModelDeletedToast: "已删除 Qwen3-VL-2B",
  a11yTranslatingStatus: "正在翻译…",
  a11yDetectingBubblesStatus: "正在检测气泡…",
  a11yBubbleResetZoom: "重置缩放",
  a11yAutoMangaBadge: "漫画",
  a11yToastMangaDetected: "已应用漫画布局",
  a11yTargetLangTitle: "目标语言",
  a11yTargetLangAuto: "跟随应用语言",
  a11yNmtPacksTitle: "离线语言包",
  a11yNmtPromptTitle: "下载离线语言包",
  a11yNmtPromptBody: (packs, size) => `下载 ${packs}（${size}）以离线翻译此页面？`,
  a11yNmtDownloadNowBtn: "立即下载",
  a11yNmtPackReadyToast: "语言包已就绪",
  a11yNmtPackDeletedToast: "已删除语言包",
  a11yTier2Unsupported: "此构建暂不支持",
  a11yPeekOriginalLabel: "查看原图",
  a11yRetryTranslateBtn: "重试",
  a11yErrorStatus: "翻译错误",
  a11yMissingPackStatus: "下载语言包",
  importMangaBtn: "导入漫画",
  importFilesOption: "文件",
  importFolderOption: "文件夹",
  viewOriginalCover: "查看原图封面",
  loadingOriginalCover: "正在加载原图…",
  sourcesSearchProgress: (done, total) => `${done}/${total} 个图源`,
};

const V11_JA: V11Dictionary = {
  settingsTabAccessibility: "アクセシビリティ",
  a11yOneHandedTitle: "片手モード",
  a11yOneHandedDefault: "デフォルト",
  a11yOneHandedLeft: "左",
  a11yOneHandedRight: "右",
  a11yBubbleZoomTitle: "吹き出し自動ズーム",
  a11yAiTranslateTitle: "翻訳オーバーレイ",
  a11yTranslationEngineTitle: "翻訳エンジン",
  a11yGgTranslateToggleTitle: "GG 翻訳を有効にする",
  a11yLocalAiTranslateToggleTitle: "ローカル AI 翻訳を有効にする",
  a11yOcrEngineTitle: "PP-OCRv6 文字認識（内蔵）",
  a11yTranslationToggleDescGg: "内蔵 OCR と GG 翻訳を追加ダウンロードなしですぐ利用できます。",
  a11yTranslationToggleDescLocalFallback:
    "ローカル AI モデルが未ダウンロードのため、自動的に GG 翻訳 (フォールバック) を使用します。",
  a11yTranslationToggleDescLocalReady:
    "Qwen3-VL-2B と作品コンテキストを用いて端末上で吹き出しを翻訳します。",
  a11yAiToolsTitle: "AI リーダー",
  aiEngineGgLabel: "GG 翻訳",
  aiEngineGgDesc: "高速・軽量",
  aiEngineLocalLabel: "ローカル AI",
  aiEngineCloudLabel: "クラウド AI",
  aiEngineLocalDesc: "文脈",
  aiPillGgBadge: "GG 翻訳",
  aiPillLocalBadge: "ローカル AI",
  aiPillGgFallbackBadge: "GG 翻訳 (フォールバック)",
  aiPillContextBadge: "AI 文脈",
  aiStatusActiveEngine: (engine) => `実行中: ${engine}`,
  aiStatusOcrReady: "OCR: 準備完了",
  aiStatusUnavailable: "状態を取得できません",
  aiStatusOcrMissing: "OCR: 未導入",
  aiStatusLocalModelReady: "ローカル AI: 準備完了",
  aiStatusLocalModelMissing: "ローカル AI: 未ダウンロード",
  aiResumeTranslation: "翻訳を再開",
  aiMainContextLabel: "作品コンテキスト",
  aiMainContextPlaceholder: "ジャンル、口調、設定、キャラクターの呼称など...",
  aiRescanContext: "再スキャン",
  aiNewCharPromptToggle: "新キャラ確認",
  aiSaveAndRetranslate: "保存してこのページを再翻訳",
  aiRetranslatePageBtn: "このページを再翻訳",
  aiNewCharPrompt: "新キャラクター: {name}（{pronouns}）。作品コンテキストに追加しますか？",
  aiNewCharAdd: "追加",
  aiNewCharEdit: "編集",
  aiNewCharNamePlaceholder: "キャラクター名",
  aiNewCharPronounsPlaceholder: "一人称・呼称",
  a11yModelSectionTitle: "翻訳モデル",
  a11yModelLiteTitle: "Lite（内蔵）",
  a11yModelLiteBadge: "Lite",
  a11yModelTier2Title: "Hy-MT3 1.8B（本地 AI）",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "準備完了",
  a11yStatusNotDownloaded: "未ダウンロード",
  a11yStatusDownloading: "ダウンロード中",
  a11yStatusVerifying: "検証中",
  a11yStatusPaused: "一時停止中",
  a11yDownloadBtn: "ダウンロード",
  a11yPauseDownloadBtn: "一時停止",
  a11yResumeDownloadBtn: "再開",
  a11yStopDownloadBtn: "完全停止",
  a11yCancelDownloadBtn: "キャンセル",
  a11yDeleteModelBtn: "削除",
  a11yShortcutLabel: "アクセシビリティ・AI",
  a11yFirstUseTitle: "AI 翻訳オーバーレイ",
  a11yFirstUseBody: "内蔵 Lite をすぐ使うか、高精度な Qwen3-VL-2B をダウンロードできます。",
  a11yFirstUseUseLite: "Lite（内蔵）を使用",
  a11yFirstUseDownloadTier2: "Qwen3-VL-2B をダウンロード",
  a11yConfirmDeleteTitle: "Qwen3-VL-2B を削除しますか？",
  a11yDownloadCompleteToast: "Qwen3-VL-2B の準備が完了しました",
  a11yDownloadPausedToast: "ダウンロードを一時停止しました",
  a11yDownloadCancelledToast: "ダウンロードをキャンセルしました",
  a11yModelDeletedToast: "Qwen3-VL-2B を削除しました",
  a11yTranslatingStatus: "翻訳中…",
  a11yDetectingBubblesStatus: "吹き出し検出中…",
  a11yBubbleResetZoom: "ズーム解除",
  a11yAutoMangaBadge: "マンガ",
  a11yToastMangaDetected: "マンガレイアウトを適用しました",
  a11yTargetLangTitle: "翻訳先の言語",
  a11yTargetLangAuto: "アプリの言語に合わせる",
  a11yNmtPacksTitle: "オフライン言語パック",
  a11yNmtPromptTitle: "オフライン言語パックをダウンロード",
  a11yNmtPromptBody: (packs, size) =>
    `${packs}（${size}）をダウンロードしてオフライン翻訳しますか？`,
  a11yNmtDownloadNowBtn: "今すぐダウンロード",
  a11yNmtPackReadyToast: "言語パックの準備が完了しました",
  a11yNmtPackDeletedToast: "言語パックを削除しました",
  a11yTier2Unsupported: "このビルドでは利用できません",
  a11yPeekOriginalLabel: "原文を表示",
  a11yRetryTranslateBtn: "再試行",
  a11yErrorStatus: "翻訳エラー",
  a11yMissingPackStatus: "パック取得",
  importMangaBtn: "マンガを取込",
  importFilesOption: "ファイル",
  importFolderOption: "フォルダ",
  viewOriginalCover: "元の表紙を見る",
  loadingOriginalCover: "高解像度を読み込み中…",
  sourcesSearchProgress: (done, total) => `${done}/${total} ソース`,
};

const V11_RU: V11Dictionary = {
  settingsTabAccessibility: "Доступность",
  a11yOneHandedTitle: "Режим одной рукой",
  a11yOneHandedDefault: "По умолчанию",
  a11yOneHandedLeft: "Слева",
  a11yOneHandedRight: "Справа",
  a11yBubbleZoomTitle: "Автозум облачков",
  a11yAiTranslateTitle: "Перевод поверх страниц",
  a11yTranslationEngineTitle: "Движок перевода",
  a11yGgTranslateToggleTitle: "Включить GG Перевод",
  a11yLocalAiTranslateToggleTitle: "Включить локальный ИИ-перевод",
  a11yOcrEngineTitle: "Распознавание текста PP-OCRv6 (встроенное)",
  a11yTranslationToggleDescGg:
    "Сразу использует встроенный OCR и GG Перевод без дополнительной загрузки моделей.",
  a11yTranslationToggleDescLocalFallback:
    "Локальная ИИ-модель не скачана — автоматически используется GG Перевод (Резерв).",
  a11yTranslationToggleDescLocalReady:
    "Переводит облачка на устройстве через Qwen3-VL-2B с учётом контекста серии.",
  a11yAiToolsTitle: "ИИ-читалка",
  aiEngineGgLabel: "GG Перевод",
  aiEngineGgDesc: "Быстрый · Лёгкий",
  aiEngineLocalLabel: "Локальный ИИ",
  aiEngineCloudLabel: "Облачный ИИ",
  aiEngineLocalDesc: "Контекст",
  aiPillGgBadge: "GG Перевод",
  aiPillLocalBadge: "Локальный ИИ",
  aiPillGgFallbackBadge: "GG Перевод (Резерв)",
  aiPillContextBadge: "ИИ-контекст",
  aiStatusActiveEngine: (engine) => `Активно: ${engine}`,
  aiStatusOcrReady: "OCR: Готов",
  aiStatusUnavailable: "Статус недоступен",
  aiStatusOcrMissing: "OCR: Не установлен",
  aiStatusLocalModelReady: "Локальный ИИ: Готов",
  aiStatusLocalModelMissing: "Локальный ИИ: Не скачан",
  aiResumeTranslation: "Продолжить перевод",
  aiMainContextLabel: "Контекст серии",
  aiMainContextPlaceholder: "Жанр, тон, сеттинг или обращения персонажей...",
  aiRescanContext: "Пересканировать",
  aiNewCharPromptToggle: "Запрос новых персонажей",
  aiSaveAndRetranslate: "Сохранить и перевести страницу",
  aiRetranslatePageBtn: "Перевести страницу снова",
  aiNewCharPrompt: "Новый персонаж: {name} ({pronouns}). Добавить в контекст серии?",
  aiNewCharAdd: "Добавить",
  aiNewCharEdit: "Изменить",
  aiNewCharNamePlaceholder: "Имя персонажа",
  aiNewCharPronounsPlaceholder: "Местоимения",
  a11yModelSectionTitle: "Модель перевода",
  a11yModelLiteTitle: "Lite (Встроенная)",
  a11yModelLiteBadge: "Lite",
  a11yModelTier2Title: "Hy-MT3 1.8B (Локальный ИИ)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "Готово",
  a11yStatusNotDownloaded: "Не загружена",
  a11yStatusDownloading: "Загрузка",
  a11yStatusVerifying: "Проверка",
  a11yStatusPaused: "Пауза",
  a11yDownloadBtn: "Скачать",
  a11yPauseDownloadBtn: "Пауза",
  a11yResumeDownloadBtn: "Продолжить",
  a11yStopDownloadBtn: "Остановить",
  a11yCancelDownloadBtn: "Отмена",
  a11yDeleteModelBtn: "Удалить",
  a11yShortcutLabel: "Доступность и ИИ",
  a11yFirstUseTitle: "ИИ-перевод поверх страниц",
  a11yFirstUseBody: "Используйте встроенную Lite сразу или скачайте Qwen3-VL-2B для высокой точности.",
  a11yFirstUseUseLite: "Использовать Lite",
  a11yFirstUseDownloadTier2: "Скачать Qwen3-VL-2B",
  a11yConfirmDeleteTitle: "Удалить Qwen3-VL-2B?",
  a11yDownloadCompleteToast: "Qwen3-VL-2B готова",
  a11yDownloadPausedToast: "Загрузка приостановлена",
  a11yDownloadCancelledToast: "Загрузка отменена",
  a11yModelDeletedToast: "Qwen3-VL-2B удалена",
  a11yTranslatingStatus: "Перевод…",
  a11yDetectingBubblesStatus: "Поиск облачков…",
  a11yBubbleResetZoom: "Сбросить зум",
  a11yAutoMangaBadge: "Манга",
  a11yToastMangaDetected: "Применён макет манги",
  a11yTargetLangTitle: "Язык перевода",
  a11yTargetLangAuto: "Как язык приложения",
  a11yNmtPacksTitle: "Офлайн языковые пакеты",
  a11yNmtPromptTitle: "Скачать языковой пакет",
  a11yNmtPromptBody: (packs, size) =>
    `Скачать ${packs} (${size}) для полного офлайн-перевода этой страницы?`,
  a11yNmtDownloadNowBtn: "Скачать сейчас",
  a11yNmtPackReadyToast: "Языковой пакет готов",
  a11yNmtPackDeletedToast: "Языковой пакет удалён",
  a11yTier2Unsupported: "Недоступно в этой сборке",
  a11yPeekOriginalLabel: "Показать оригинал",
  a11yRetryTranslateBtn: "Повторить",
  a11yErrorStatus: "Ошибка перевода",
  a11yMissingPackStatus: "Скачать пакет",
  importMangaBtn: "Импорт манги",
  importFilesOption: "Файлы",
  importFolderOption: "Папка",
  viewOriginalCover: "Открыть оригинал обложки",
  loadingOriginalCover: "Загрузка оригинала…",
  sourcesSearchProgress: (done, total) => `${done}/${total} источн.`,
};

const V11_KO: V11Dictionary = {
  settingsTabAccessibility: "접근성",
  a11yOneHandedTitle: "한 손 모드",
  a11yOneHandedDefault: "기본값",
  a11yOneHandedLeft: "왼쪽",
  a11yOneHandedRight: "오른쪽",
  a11yBubbleZoomTitle: "말풍선 자동 확대",
  a11yAiTranslateTitle: "번역 오버레이",
  a11yTranslationEngineTitle: "번역 엔진",
  a11yGgTranslateToggleTitle: "GG 번역 켜기",
  a11yLocalAiTranslateToggleTitle: "로컬 AI 번역 켜기",
  a11yOcrEngineTitle: "PP-OCRv6 문자 인식 (내장)",
  a11yTranslationToggleDescGg: "추가 다운로드 없이 내장 OCR과 GG 번역을 즉시 사용합니다.",
  a11yTranslationToggleDescLocalFallback:
    "로컬 AI 모델이 아직 다운로드되지 않아 자동으로 GG 번역 (대체)을 사용합니다.",
  a11yTranslationToggleDescLocalReady:
    "작품 컨텍스트와 함께 기기에서 Qwen3-VL-2B로 말풍선을 번역합니다.",
  a11yAiToolsTitle: "AI 리더",
  aiEngineGgLabel: "GG 번역",
  aiEngineGgDesc: "빠름 · 가벼움",
  aiEngineLocalLabel: "로컬 AI",
  aiEngineCloudLabel: "클라우드 AI",
  aiEngineLocalDesc: "문맥",
  aiPillGgBadge: "GG 번역",
  aiPillLocalBadge: "로컬 AI",
  aiPillGgFallbackBadge: "GG 번역 (대체)",
  aiPillContextBadge: "AI 문맥",
  aiStatusActiveEngine: (engine) => `실행 중: ${engine}`,
  aiStatusOcrReady: "OCR: 준비됨",
  aiStatusUnavailable: "상태를 확인할 수 없음",
  aiStatusOcrMissing: "OCR: 누락됨",
  aiStatusLocalModelReady: "로컬 AI: 준비됨",
  aiStatusLocalModelMissing: "로컬 AI: 다운로드 안 됨",
  aiResumeTranslation: "번역 재개",
  aiMainContextLabel: "작품 컨텍스트",
  aiMainContextPlaceholder: "장르, 어조, 배경 또는 캐릭터 호칭...",
  aiRescanContext: "다시 스캔",
  aiNewCharPromptToggle: "새 캐릭터 알림",
  aiSaveAndRetranslate: "저장 후 현재 페이지 다시 번역",
  aiRetranslatePageBtn: "현재 페이지 다시 번역",
  aiNewCharPrompt: "새 캐릭터: {name} ({pronouns}). 작품 컨텍스트에 추가할까요?",
  aiNewCharAdd: "추가",
  aiNewCharEdit: "편집",
  aiNewCharNamePlaceholder: "캐릭터 이름",
  aiNewCharPronounsPlaceholder: "호칭/대명사",
  a11yModelSectionTitle: "번역 모델",
  a11yModelLiteTitle: "Lite (기본 내장)",
  a11yModelLiteBadge: "Lite",
  a11yModelTier2Title: "Hy-MT3 1.8B (로컬 AI)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "준비됨",
  a11yStatusNotDownloaded: "다운로드 안 됨",
  a11yStatusDownloading: "다운로드 중",
  a11yStatusVerifying: "검증 중",
  a11yStatusPaused: "일시정지됨",
  a11yDownloadBtn: "다운로드",
  a11yPauseDownloadBtn: "일시정지",
  a11yResumeDownloadBtn: "계속",
  a11yStopDownloadBtn: "완전 중지",
  a11yCancelDownloadBtn: "취소",
  a11yDeleteModelBtn: "삭제",
  a11yShortcutLabel: "접근성 및 AI",
  a11yFirstUseTitle: "AI 번역 오버레이",
  a11yFirstUseBody: "내장 Lite를 바로 사용하거나 높은 정확도를 위해 Qwen3-VL-2B를 다운로드하세요.",
  a11yFirstUseUseLite: "Lite 사용 (내장)",
  a11yFirstUseDownloadTier2: "Qwen3-VL-2B 다운로드",
  a11yConfirmDeleteTitle: "Qwen3-VL-2B를 삭제할까요?",
  a11yDownloadCompleteToast: "Qwen3-VL-2B 준비 완료",
  a11yDownloadPausedToast: "다운로드 일시정지됨",
  a11yDownloadCancelledToast: "다운로드 취소됨",
  a11yModelDeletedToast: "Qwen3-VL-2B 삭제됨",
  a11yTranslatingStatus: "번역 중…",
  a11yDetectingBubblesStatus: "말풍선 감지 중…",
  a11yBubbleResetZoom: "확대 초기화",
  a11yAutoMangaBadge: "망가",
  a11yToastMangaDetected: "망가 레이아웃 적용됨",
  a11yTargetLangTitle: "번역 대상 언어",
  a11yTargetLangAuto: "앱 언어 따르기",
  a11yNmtPacksTitle: "오프라인 언어 팩",
  a11yNmtPromptTitle: "오프라인 언어 팩 다운로드",
  a11yNmtPromptBody: (packs, size) =>
    `이 페이지를 오프라인 번역하려면 ${packs} (${size})을(를) 다운로드할까요?`,
  a11yNmtDownloadNowBtn: "지금 다운로드",
  a11yNmtPackReadyToast: "언어 팩 준비 완료",
  a11yNmtPackDeletedToast: "언어 팩 삭제됨",
  a11yTier2Unsupported: "이 빌드에서는 지원되지 않음",
  a11yPeekOriginalLabel: "원본 보기",
  a11yRetryTranslateBtn: "다시 시도",
  a11yErrorStatus: "번역 오류",
  a11yMissingPackStatus: "팩 다운로드",
  importMangaBtn: "만화 가져오기",
  importFilesOption: "파일",
  importFolderOption: "폴더",
  viewOriginalCover: "원본 표지 보기",
  loadingOriginalCover: "원본 해상도 불러오는 중…",
  sourcesSearchProgress: (done, total) => `${done}/${total} 소스`,
};

const V11_TH: V11Dictionary = {
  settingsTabAccessibility: "การช่วยการเข้าถึง",
  a11yOneHandedTitle: "โหมดมือเดียว",
  a11yOneHandedDefault: "ค่าเริ่มต้น",
  a11yOneHandedLeft: "ซ้าย",
  a11yOneHandedRight: "ขวา",
  a11yBubbleZoomTitle: "ซูมบอลลูนอัตโนมัติ",
  a11yAiTranslateTitle: "แปลภาษาบนหน้า",
  a11yTranslationEngineTitle: "เอนจินแปลภาษา",
  a11yGgTranslateToggleTitle: "เปิดใช้ GG แปลภาษา",
  a11yLocalAiTranslateToggleTitle: "เปิดใช้แปลภาษา AI ในเครื่อง",
  a11yOcrEngineTitle: "รู้จำข้อความ PP-OCRv6 (ในตัว)",
  a11yTranslationToggleDescGg: "ใช้ OCR ในตัวและ GG แปลภาษาได้ทันทีโดยไม่ต้องดาวน์โหลดเพิ่ม",
  a11yTranslationToggleDescLocalFallback:
    "ยังไม่ได้ดาวน์โหลดโมเดล AI ในเครื่อง ระบบจะสลับไปใช้ GG แปลภาษา (สำรอง) อัตโนมัติ",
  a11yTranslationToggleDescLocalReady:
    "แปลบอลลูนบนอุปกรณ์ด้วย Qwen3-VL-2B พร้อมบริบทของเรื่อง",
  a11yAiToolsTitle: "ตัวช่วย AI",
  aiEngineGgLabel: "GG แปลภาษา",
  aiEngineGgDesc: "เร็ว · เบา",
  aiEngineLocalLabel: "AI ในเครื่อง",
  aiEngineCloudLabel: "AI บนคลาวด์",
  aiEngineLocalDesc: "บริบท",
  aiPillGgBadge: "GG แปลภาษา",
  aiPillLocalBadge: "AI ในเครื่อง",
  aiPillGgFallbackBadge: "GG แปลภาษา (สำรอง)",
  aiPillContextBadge: "AI บริบท",
  aiStatusActiveEngine: (engine) => `กำลังทำงาน: ${engine}`,
  aiStatusOcrReady: "OCR: พร้อมใช้งาน",
  aiStatusUnavailable: "ไม่สามารถตรวจสอบสถานะได้",
  aiStatusOcrMissing: "OCR: ไม่พบแพ็ก",
  aiStatusLocalModelReady: "AI ในเครื่อง: พร้อมใช้งาน",
  aiStatusLocalModelMissing: "AI ในเครื่อง: ยังไม่ได้ดาวน์โหลด",
  aiResumeTranslation: "แปลต่อ",
  aiMainContextLabel: "บริบทของเรื่อง",
  aiMainContextPlaceholder: "แนวเรื่อง น้ำเสียง ฉาก หรือสรรพนามตัวละคร...",
  aiRescanContext: "สแกนใหม่",
  aiNewCharPromptToggle: "ถามตัวละครใหม่",
  aiSaveAndRetranslate: "บันทึกและแปลหน้านี้ใหม่",
  aiRetranslatePageBtn: "แปลหน้านี้ใหม่",
  aiNewCharPrompt: "ตัวละครใหม่: {name} ({pronouns}) เพิ่มลงในบริบทของเรื่องหรือไม่?",
  aiNewCharAdd: "เพิ่ม",
  aiNewCharEdit: "แก้ไข",
  aiNewCharNamePlaceholder: "ชื่อตัวละคร",
  aiNewCharPronounsPlaceholder: "สรรพนาม",
  a11yModelSectionTitle: "โมเดลแปลภาษา",
  a11yModelLiteTitle: "Lite (ในตัว)",
  a11yModelLiteBadge: "Lite",
  a11yModelTier2Title: "Hy-MT3 1.8B (AI ในเครื่อง)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "พร้อมใช้งาน",
  a11yStatusNotDownloaded: "ยังไม่ดาวน์โหลด",
  a11yStatusDownloading: "กำลังดาวน์โหลด",
  a11yStatusVerifying: "กำลังตรวจสอบ",
  a11yStatusPaused: "หยุดชั่วคราว",
  a11yDownloadBtn: "ดาวน์โหลด",
  a11yPauseDownloadBtn: "หยุดชั่วคราว",
  a11yResumeDownloadBtn: "ดาวน์โหลดต่อ",
  a11yStopDownloadBtn: "หยุดถาวร",
  a11yCancelDownloadBtn: "ยกเลิก",
  a11yDeleteModelBtn: "ลบ",
  a11yShortcutLabel: "การเข้าถึง & AI",
  a11yFirstUseTitle: "แปลภาษา AI บนหน้า",
  a11yFirstUseBody: "ใช้ Lite ในตัวได้ทันที หรือดาวน์โหลด Qwen3-VL-2B เพื่อความแม่นยำสูงขึ้น",
  a11yFirstUseUseLite: "ใช้ Lite (ในตัว)",
  a11yFirstUseDownloadTier2: "ดาวน์โหลด Qwen3-VL-2B",
  a11yConfirmDeleteTitle: "ลบโมเดล Qwen3-VL-2B?",
  a11yDownloadCompleteToast: "Qwen3-VL-2B พร้อมใช้งานแล้ว",
  a11yDownloadPausedToast: "หยุดการดาวน์โหลดชั่วคราวแล้ว",
  a11yDownloadCancelledToast: "ยกเลิกการดาวน์โหลดแล้ว",
  a11yModelDeletedToast: "ลบ Qwen3-VL-2B แล้ว",
  a11yTranslatingStatus: "กำลังแปล…",
  a11yDetectingBubblesStatus: "กำลังตรวจจับบอลลูน…",
  a11yBubbleResetZoom: "รีเซ็ตการซูม",
  a11yAutoMangaBadge: "มังงะ",
  a11yToastMangaDetected: "ใช้เลย์เอาต์มังงะแล้ว",
  a11yTargetLangTitle: "ภาษาเป้าหมาย",
  a11yTargetLangAuto: "ตามภาษาของแอป",
  a11yNmtPacksTitle: "ชุดภาษาออฟไลน์",
  a11yNmtPromptTitle: "ดาวน์โหลดชุดภาษาออฟไลน์",
  a11yNmtPromptBody: (packs, size) =>
    `ดาวน์โหลด ${packs} (${size}) เพื่อแปลหน้านี้ออฟไลน์ทั้งหมดหรือไม่?`,
  a11yNmtDownloadNowBtn: "ดาวน์โหลดเลย",
  a11yNmtPackReadyToast: "ชุดภาษาพร้อมใช้งานแล้ว",
  a11yNmtPackDeletedToast: "ลบชุดภาษาแล้ว",
  a11yTier2Unsupported: "ไม่รองรับในบิลด์นี้",
  a11yPeekOriginalLabel: "ดูต้นฉบับ",
  a11yRetryTranslateBtn: "ลองใหม่",
  a11yErrorStatus: "ข้อผิดพลาดการแปล",
  a11yMissingPackStatus: "ดาวน์โหลดชุดภาษา",
  importMangaBtn: "นำเข้ามังงะ",
  importFilesOption: "ไฟล์",
  importFolderOption: "โฟลเดอร์",
  viewOriginalCover: "ดูภาพปกต้นฉบับ",
  loadingOriginalCover: "กำลังโหลดความละเอียดเต็ม…",
  sourcesSearchProgress: (done, total) => `${done}/${total} แหล่ง`,
};

const V11_DICTIONARIES: Record<Language, V11Dictionary> = {
  en: V11_EN,
  vi: V11_VI,
  zh: V11_ZH,
  ja: V11_JA,
  ru: V11_RU,
  ko: V11_KO,
  th: V11_TH,
};

interface V12Dictionary {
  chapterAccessFilterLabel: string;
  chapterAccessAll: string;
  chapterAccessFree: string;
  chapterAccessWaitFree: string;
  chapterAccessLocked: string;
  chapterAccessWaitFreeUntil: (when: string) => string;
  chapterAccessFilterEmpty: string;
  chapterAccessResetFilter: string;
  chapterLockLockedTitle: string;
  chapterLockLockedDesc: string;
  chapterLockWaitFreeTitle: string;
  chapterLockWaitFreeDesc: string;
  chapterLockPrevFreeBtn: string;
  chapterLockNextFreeBtn: string;
  chapterLockOpenSourceBtn: string;
  chapterLockBackToManga: string;
  chapterLockNoFreeChapters: string;
  mangaAgeRatingLabel: string;
  mangaScanlationGroupLabel: string;
}

const V12_EN: V12Dictionary = {
  chapterAccessFilterLabel: "Access",
  chapterAccessAll: "All",
  chapterAccessFree: "Free",
  chapterAccessWaitFree: "Wait-Free",
  chapterAccessLocked: "Locked",
  chapterAccessWaitFreeUntil: (when: string) => `Unlocks ${when}`,
  chapterAccessFilterEmpty: "No chapters match this access filter.",
  chapterAccessResetFilter: "Show all chapters",
  chapterLockLockedTitle: "Chapter is locked",
  chapterLockLockedDesc:
    "This chapter requires a paid unlock, coins, or subscription on the source website.",
  chapterLockWaitFreeTitle: "Wait-Free chapter",
  chapterLockWaitFreeDesc:
    "This chapter unlocks on a wait timer or requires a free pass on the source website.",
  chapterLockPrevFreeBtn: "Previous free chapter",
  chapterLockNextFreeBtn: "Next free chapter",
  chapterLockOpenSourceBtn: "Open on source website",
  chapterLockBackToManga: "Back to manga",
  chapterLockNoFreeChapters: "No free chapters are available for this series yet.",
  mangaAgeRatingLabel: "Rating",
  mangaScanlationGroupLabel: "Group",
};

const V12_VI: V12Dictionary = {
  chapterAccessFilterLabel: "Quyền đọc",
  chapterAccessAll: "Tất cả",
  chapterAccessFree: "Miễn phí",
  chapterAccessWaitFree: "Chờ miễn phí",
  chapterAccessLocked: "Đã khóa",
  chapterAccessWaitFreeUntil: (when: string) => `Mở khóa ${when}`,
  chapterAccessFilterEmpty: "Không có chương nào khớp bộ lọc quyền đọc.",
  chapterAccessResetFilter: "Hiện tất cả chương",
  chapterLockLockedTitle: "Chương đã bị khóa",
  chapterLockLockedDesc:
    "Chương này yêu cầu mở khóa trả phí, xu hoặc gói đăng ký trên trang nguồn.",
  chapterLockWaitFreeTitle: "Chương chờ miễn phí",
  chapterLockWaitFreeDesc:
    "Chương này mở khóa theo bộ đếm thời gian chờ hoặc cần vé miễn phí trên trang nguồn.",
  chapterLockPrevFreeBtn: "Chương miễn phí trước",
  chapterLockNextFreeBtn: "Chương miễn phí tiếp",
  chapterLockOpenSourceBtn: "Mở trên trang nguồn",
  chapterLockBackToManga: "Quay lại truyện",
  chapterLockNoFreeChapters: "Hiện chưa có chương miễn phí nào trong bộ truyện này.",
  mangaAgeRatingLabel: "Độ tuổi",
  mangaScanlationGroupLabel: "Nhóm dịch",
};

const V12_ZH: V12Dictionary = {
  chapterAccessFilterLabel: "阅读权限",
  chapterAccessAll: "全部",
  chapterAccessFree: "免费",
  chapterAccessWaitFree: "等待免费",
  chapterAccessLocked: "已锁定",
  chapterAccessWaitFreeUntil: (when: string) => `${when} 解锁`,
  chapterAccessFilterEmpty: "没有符合此权限筛选条件的章节。",
  chapterAccessResetFilter: "显示全部章节",
  chapterLockLockedTitle: "章节已锁定",
  chapterLockLockedDesc: "此章节需要在源网站付费解锁、使用代币或订阅后才能阅读。",
  chapterLockWaitFreeTitle: "等待免费章节",
  chapterLockWaitFreeDesc: "此章节需等待倒计时结束或在源网站领取免费券后解锁。",
  chapterLockPrevFreeBtn: "上一免费章节",
  chapterLockNextFreeBtn: "下一免费章节",
  chapterLockOpenSourceBtn: "在源网站打开",
  chapterLockBackToManga: "返回漫画详情",
  chapterLockNoFreeChapters: "该作品暂无可免费阅读的章节。",
  mangaAgeRatingLabel: "分级",
  mangaScanlationGroupLabel: "汉化组",
};

const V12_JA: V12Dictionary = {
  chapterAccessFilterLabel: "閲覧条件",
  chapterAccessAll: "すべて",
  chapterAccessFree: "無料",
  chapterAccessWaitFree: "待てば無料",
  chapterAccessLocked: "ロック中",
  chapterAccessWaitFreeUntil: (when: string) => `${when}に解放`,
  chapterAccessFilterEmpty: "この条件に一致する話はありません。",
  chapterAccessResetFilter: "すべての話を表示",
  chapterLockLockedTitle: "この話はロックされています",
  chapterLockLockedDesc:
    "この話を読むには、配信元サイトでの購入・コイン・サブスクリプションが必要です。",
  chapterLockWaitFreeTitle: "待てば無料の話",
  chapterLockWaitFreeDesc:
    "この話は配信元サイトでの待機時間経過または無料チケットで解放されます。",
  chapterLockPrevFreeBtn: "前の無料話へ",
  chapterLockNextFreeBtn: "次の無料話へ",
  chapterLockOpenSourceBtn: "配信元サイトで開く",
  chapterLockBackToManga: "作品ページへ戻る",
  chapterLockNoFreeChapters: "この作品には現在無料で読める話がありません。",
  mangaAgeRatingLabel: "年齢制限",
  mangaScanlationGroupLabel: "グループ",
};

const V12_RU: V12Dictionary = {
  chapterAccessFilterLabel: "Доступ",
  chapterAccessAll: "Все",
  chapterAccessFree: "Бесплатно",
  chapterAccessWaitFree: "Ожидание",
  chapterAccessLocked: "Платно",
  chapterAccessWaitFreeUntil: (when: string) => `Откроется: ${when}`,
  chapterAccessFilterEmpty: "Нет глав для выбранного фильтра доступа.",
  chapterAccessResetFilter: "Показать все главы",
  chapterLockLockedTitle: "Глава заблокирована",
  chapterLockLockedDesc:
    "Для чтения этой главы требуется покупка, монеты или подписка на сайте-источнике.",
  chapterLockWaitFreeTitle: "Бесплатно после ожидания",
  chapterLockWaitFreeDesc:
    "Эта глава откроется по таймеру ожидания или по бесплатному пропуску на сайте-источнике.",
  chapterLockPrevFreeBtn: "Предыдущая бесплатная",
  chapterLockNextFreeBtn: "Следующая бесплатная",
  chapterLockOpenSourceBtn: "Открыть на сайте",
  chapterLockBackToManga: "К странице манги",
  chapterLockNoFreeChapters: "В этой серии пока нет бесплатных глав.",
  mangaAgeRatingLabel: "Рейтинг",
  mangaScanlationGroupLabel: "Команда",
};

const V12_KO: V12Dictionary = {
  chapterAccessFilterLabel: "열람 상태",
  chapterAccessAll: "전체",
  chapterAccessFree: "무료",
  chapterAccessWaitFree: "기다무",
  chapterAccessLocked: "잠김",
  chapterAccessWaitFreeUntil: (when: string) => `${when} 해제`,
  chapterAccessFilterEmpty: "선택한 열람 조건에 맞는 화가 없습니다.",
  chapterAccessResetFilter: "모든 화 보기",
  chapterLockLockedTitle: "잠긴 회차입니다",
  chapterLockLockedDesc:
    "이 회차는 원본 사이트에서 유료 결제, 코인 또는 구독이 필요합니다.",
  chapterLockWaitFreeTitle: "기다리면 무료 회차",
  chapterLockWaitFreeDesc:
    "이 회차는 대기 시간이 지나거나 원본 사이트의 무료 이용권으로 열람할 수 있습니다.",
  chapterLockPrevFreeBtn: "이전 무료 화",
  chapterLockNextFreeBtn: "다음 무료 화",
  chapterLockOpenSourceBtn: "원본 사이트에서 열기",
  chapterLockBackToManga: "작품 페이지로",
  chapterLockNoFreeChapters: "현재 무료로 볼 수 있는 회차가 없습니다.",
  mangaAgeRatingLabel: "연령 등급",
  mangaScanlationGroupLabel: "번역팀",
};

const V12_TH: V12Dictionary = {
  chapterAccessFilterLabel: "สิทธิ์การอ่าน",
  chapterAccessAll: "ทั้งหมด",
  chapterAccessFree: "ฟรี",
  chapterAccessWaitFree: "รออ่านฟรี",
  chapterAccessLocked: "ล็อกอยู่",
  chapterAccessWaitFreeUntil: (when: string) => `ปลดล็อก ${when}`,
  chapterAccessFilterEmpty: "ไม่มีตอนที่ตรงกับตัวกรองสิทธิ์การอ่านนี้",
  chapterAccessResetFilter: "แสดงทุกตอน",
  chapterLockLockedTitle: "ตอนนี้ถูกล็อกอยู่",
  chapterLockLockedDesc:
    "ตอนนี้ต้องปลดล็อกแบบชำระเงิน ใช้เหรียญ หรือสมัครสมาชิกบนเว็บไซต์ต้นทาง",
  chapterLockWaitFreeTitle: "ตอนรออ่านฟรี",
  chapterLockWaitFreeDesc:
    "ตอนนี้จะปลดล็อกเมื่อครบเวลารอ หรือใช้บัตรอ่านฟรีบนเว็บไซต์ต้นทาง",
  chapterLockPrevFreeBtn: "ตอนฟรีก่อนหน้า",
  chapterLockNextFreeBtn: "ตอนฟรีถัดไป",
  chapterLockOpenSourceBtn: "เปิดบนเว็บต้นทาง",
  chapterLockBackToManga: "กลับไปหน้ามังงะ",
  chapterLockNoFreeChapters: "ยังไม่มีตอนที่อ่านฟรีได้ในเรื่องนี้",
  mangaAgeRatingLabel: "เรตอายุ",
  mangaScanlationGroupLabel: "กลุ่มแปล",
};

const V12_DICTIONARIES: Record<Language, V12Dictionary> = {
  en: V12_EN,
  vi: V12_VI,
  zh: V12_ZH,
  ja: V12_JA,
  ru: V12_RU,
  ko: V12_KO,
  th: V12_TH,
};

export interface V13Dictionary {
  extUrlPickerTitle: string;
  extUrlHistoryTitle: string;
  extUrlHistoryCountLabel: (n: number) => string;
  extUrlSourceCountLabel: (n: number) => string;
  extUrlLastFetchedLabel: (when: string) => string;
  extUrlOpenHistoryBtn: string;
  extUrlRefreshBtn: string;
  extUrlSearchPlaceholder: string;
  extUrlAllLangs: string;
  extUrlFilterAll: string;
  extUrlFilterSafe: string;
  extUrlFilterAdult: string;
  extUrlNoMatchingSources: string;
  extUrlAlreadyAddedBadge: string;
  extUrlShowMoreBtn: (remaining: number) => string;
  extUrlSelectVisibleBtn: string;
  extUrlClearSelectionBtn: string;
  extUrlAddSelectedBtn: (n: number) => string;
  extUrlImportedToast: (n: number) => string;
  extUrlHistoryDeletedToast: string;
  extUrlBinaryUnsupported: string;
  readingNotifSection: string;
  readingNotifEnableLabel: string;
  readingNotifEnableDesc: string;
  readingNotifPrivacyLabel: string;
  readingNotifPrivacyDesc: string;
  readingNotifPrivacyAuto: string;
  readingNotifPrivacyAlways: string;
  readingNotifPrivacyOff: string;
  readingNotifChapterShort: string;
  readingNotifPageLabel: string;
  readingNotifOpenPopupAction: string;
  readingNotifPrivacyTitle: string;
  readingNotifPrivacySubtitle: string;
}

const V13_EN: V13Dictionary = {
  extUrlPickerTitle: "Select Sources",
  extUrlHistoryTitle: "Extension URL History",
  extUrlHistoryCountLabel: (n: number) => (n === 1 ? "1 saved URL" : `${n} saved URLs`),
  extUrlSourceCountLabel: (n: number) => (n === 1 ? "1 source" : `${n} sources`),
  extUrlLastFetchedLabel: (when: string) => `Updated ${when}`,
  extUrlOpenHistoryBtn: "Open",
  extUrlRefreshBtn: "Refresh",
  extUrlSearchPlaceholder: "Search by name or domain...",
  extUrlAllLangs: "All languages",
  extUrlFilterAll: "All",
  extUrlFilterSafe: "Safe",
  extUrlFilterAdult: "18+",
  extUrlNoMatchingSources: "No matching sources found.",
  extUrlAlreadyAddedBadge: "Added",
  extUrlShowMoreBtn: (remaining: number) => `Show more (${remaining})`,
  extUrlSelectVisibleBtn: "Select visible",
  extUrlClearSelectionBtn: "Clear",
  extUrlAddSelectedBtn: (n: number) => (n === 1 ? "Add 1 source" : `Add ${n} sources`),
  extUrlImportedToast: (n: number) => (n === 1 ? "Added 1 source." : `Added ${n} sources.`),
  extUrlHistoryDeletedToast: "History entry removed.",
  extUrlBinaryUnsupported:
    "Direct binary packages are not supported. Paste an extension index URL instead.",
  readingNotifSection: "Reading Progress Notification",
  readingNotifEnableLabel: "Show reading progress",
  readingNotifEnableDesc: "Silent notification to resume or open in pop-up",
  readingNotifPrivacyLabel: "Privacy Mode",
  readingNotifPrivacyDesc: "Mask sensitive titles and covers on lock screen",
  readingNotifPrivacyAuto: "Auto",
  readingNotifPrivacyAlways: "Always",
  readingNotifPrivacyOff: "Off",
  readingNotifChapterShort: "Ch.",
  readingNotifPageLabel: "Page",
  readingNotifOpenPopupAction: "Open Pop-up",
  readingNotifPrivacyTitle: "Reading in progress",
  readingNotifPrivacySubtitle: "Tap to resume",
};

const V13_VI: V13Dictionary = {
  extUrlPickerTitle: "Chọn nguồn truyện",
  extUrlHistoryTitle: "Lịch sử URL tiện ích",
  extUrlHistoryCountLabel: (n: number) => `${n} URL đã lưu`,
  extUrlSourceCountLabel: (n: number) => `${n} nguồn truyện`,
  extUrlLastFetchedLabel: (when: string) => `Cập nhật ${when}`,
  extUrlOpenHistoryBtn: "Mở danh sách",
  extUrlRefreshBtn: "Làm mới",
  extUrlSearchPlaceholder: "Tìm theo tên hoặc tên miền...",
  extUrlAllLangs: "Tất cả ngôn ngữ",
  extUrlFilterAll: "Tất cả",
  extUrlFilterSafe: "An toàn",
  extUrlFilterAdult: "18+",
  extUrlNoMatchingSources: "Không tìm thấy nguồn truyện phù hợp.",
  extUrlAlreadyAddedBadge: "Đã thêm",
  extUrlShowMoreBtn: (remaining: number) => `Hiện thêm (${remaining})`,
  extUrlSelectVisibleBtn: "Chọn đang hiện",
  extUrlClearSelectionBtn: "Bỏ chọn",
  extUrlAddSelectedBtn: (n: number) => `Thêm ${n} nguồn`,
  extUrlImportedToast: (n: number) => `Đã thêm ${n} nguồn truyện.`,
  extUrlHistoryDeletedToast: "Đã xóa mục lịch sử.",
  extUrlBinaryUnsupported:
    "Không hỗ trợ gói nhị phân trực tiếp. Hãy dán URL danh mục tiện ích.",
  readingNotifSection: "Thông báo tiến trình đọc",
  readingNotifEnableLabel: "Hiển thị tiến trình đọc",
  readingNotifEnableDesc: "Thông báo im lặng để đọc tiếp hoặc mở cửa sổ nổi",
  readingNotifPrivacyLabel: "Chế độ riêng tư",
  readingNotifPrivacyDesc: "Ẩn tiêu đề và ảnh bìa nhạy cảm trên màn hình khóa",
  readingNotifPrivacyAuto: "Tự động",
  readingNotifPrivacyAlways: "Luôn bật",
  readingNotifPrivacyOff: "Tắt",
  readingNotifChapterShort: "Chương",
  readingNotifPageLabel: "Trang",
  readingNotifOpenPopupAction: "Mở cửa sổ nổi",
  readingNotifPrivacyTitle: "Đang đọc truyện",
  readingNotifPrivacySubtitle: "Chạm để đọc tiếp",
};

const V13_ZH: V13Dictionary = {
  extUrlPickerTitle: "选择漫画源",
  extUrlHistoryTitle: "扩展 URL 历史",
  extUrlHistoryCountLabel: (n: number) => `${n} 条记录`,
  extUrlSourceCountLabel: (n: number) => `${n} 个源`,
  extUrlLastFetchedLabel: (when: string) => `更新于 ${when}`,
  extUrlOpenHistoryBtn: "打开",
  extUrlRefreshBtn: "刷新",
  extUrlSearchPlaceholder: "按名称或域名搜索...",
  extUrlAllLangs: "全部语言",
  extUrlFilterAll: "全部",
  extUrlFilterSafe: "安全",
  extUrlFilterAdult: "18+",
  extUrlNoMatchingSources: "未找到匹配的源。",
  extUrlAlreadyAddedBadge: "已添加",
  extUrlShowMoreBtn: (remaining: number) => `显示更多 (${remaining})`,
  extUrlSelectVisibleBtn: "选择当前列表",
  extUrlClearSelectionBtn: "清除",
  extUrlAddSelectedBtn: (n: number) => `添加 ${n} 个源`,
  extUrlImportedToast: (n: number) => `已添加 ${n} 个源。`,
  extUrlHistoryDeletedToast: "已删除历史记录。",
  extUrlBinaryUnsupported: "不支持直接导入二进制扩展包，请粘贴扩展索引 URL。",
  readingNotifSection: "阅读进度通知",
  readingNotifEnableLabel: "显示阅读进度",
  readingNotifEnableDesc: "静默通知，快速继续阅读或以悬浮窗打开",
  readingNotifPrivacyLabel: "隐私模式",
  readingNotifPrivacyDesc: "在锁屏界面隐藏敏感标题与封面",
  readingNotifPrivacyAuto: "自动",
  readingNotifPrivacyAlways: "始终",
  readingNotifPrivacyOff: "关闭",
  readingNotifChapterShort: "章节",
  readingNotifPageLabel: "页",
  readingNotifOpenPopupAction: "悬浮窗打开",
  readingNotifPrivacyTitle: "正在阅读",
  readingNotifPrivacySubtitle: "点击继续阅读",
};

const V13_JA: V13Dictionary = {
  extUrlPickerTitle: "ソースを選択",
  extUrlHistoryTitle: "拡張URL履歴",
  extUrlHistoryCountLabel: (n: number) => `${n} 件の履歴`,
  extUrlSourceCountLabel: (n: number) => `${n} 件のソース`,
  extUrlLastFetchedLabel: (when: string) => `更新: ${when}`,
  extUrlOpenHistoryBtn: "開く",
  extUrlRefreshBtn: "更新",
  extUrlSearchPlaceholder: "名前またはドメインで検索...",
  extUrlAllLangs: "すべての言語",
  extUrlFilterAll: "すべて",
  extUrlFilterSafe: "一般",
  extUrlFilterAdult: "18+",
  extUrlNoMatchingSources: "一致するソースが見つかりません。",
  extUrlAlreadyAddedBadge: "追加済み",
  extUrlShowMoreBtn: (remaining: number) => `さらに表示 (${remaining})`,
  extUrlSelectVisibleBtn: "表示中を選択",
  extUrlClearSelectionBtn: "クリア",
  extUrlAddSelectedBtn: (n: number) => `${n} 件を追加`,
  extUrlImportedToast: (n: number) => `${n} 件のソースを追加しました。`,
  extUrlHistoryDeletedToast: "履歴を削除しました。",
  extUrlBinaryUnsupported:
    "バイナリパッケージの直接URLには非対応です。インデックスURLを貼り付けてください。",
  readingNotifSection: "読書進捗通知",
  readingNotifEnableLabel: "読書進捗を表示",
  readingNotifEnableDesc: "静音通知から続き読みやポップアップ表示",
  readingNotifPrivacyLabel: "プライバシーモード",
  readingNotifPrivacyDesc: "ロック画面で対象作品のタイトルと表紙を隠す",
  readingNotifPrivacyAuto: "自動",
  readingNotifPrivacyAlways: "常に",
  readingNotifPrivacyOff: "オフ",
  readingNotifChapterShort: "Ch.",
  readingNotifPageLabel: "ページ",
  readingNotifOpenPopupAction: "ポップアップで開く",
  readingNotifPrivacyTitle: "読書中",
  readingNotifPrivacySubtitle: "タップして再開",
};

const V13_RU: V13Dictionary = {
  extUrlPickerTitle: "Выбор источников",
  extUrlHistoryTitle: "История URL расширений",
  extUrlHistoryCountLabel: (n: number) => `Сохранено URL: ${n}`,
  extUrlSourceCountLabel: (n: number) => `Источников: ${n}`,
  extUrlLastFetchedLabel: (when: string) => `Обновлено: ${when}`,
  extUrlOpenHistoryBtn: "Открыть",
  extUrlRefreshBtn: "Обновить",
  extUrlSearchPlaceholder: "Поиск по названию или домену...",
  extUrlAllLangs: "Все языки",
  extUrlFilterAll: "Все",
  extUrlFilterSafe: "Безопасные",
  extUrlFilterAdult: "18+",
  extUrlNoMatchingSources: "Подходящие источники не найдены.",
  extUrlAlreadyAddedBadge: "Добавлено",
  extUrlShowMoreBtn: (remaining: number) => `Показать ещё (${remaining})`,
  extUrlSelectVisibleBtn: "Выбрать видимые",
  extUrlClearSelectionBtn: "Сбросить",
  extUrlAddSelectedBtn: (n: number) => `Добавить (${n})`,
  extUrlImportedToast: (n: number) => `Добавлено источников: ${n}.`,
  extUrlHistoryDeletedToast: "Запись истории удалена.",
  extUrlBinaryUnsupported:
    "Прямые бинарные пакеты не поддерживаются. Вставьте URL индекса репозитория.",
  readingNotifSection: "Уведомление о чтении",
  readingNotifEnableLabel: "Показывать прогресс чтения",
  readingNotifEnableDesc: "Тихое уведомление для продолжения или всплывающего окна",
  readingNotifPrivacyLabel: "Режим приватности",
  readingNotifPrivacyDesc: "Скрывать чувствительные названия и обложки на экране блокировки",
  readingNotifPrivacyAuto: "Авто",
  readingNotifPrivacyAlways: "Всегда",
  readingNotifPrivacyOff: "Выкл",
  readingNotifChapterShort: "Гл.",
  readingNotifPageLabel: "Стр.",
  readingNotifOpenPopupAction: "Всплывающее окно",
  readingNotifPrivacyTitle: "Идёт чтение",
  readingNotifPrivacySubtitle: "Нажмите, чтобы продолжить",
};

const V13_KO: V13Dictionary = {
  extUrlPickerTitle: "소스 선택",
  extUrlHistoryTitle: "확장 URL 기록",
  extUrlHistoryCountLabel: (n: number) => `저장된 URL ${n}개`,
  extUrlSourceCountLabel: (n: number) => `소스 ${n}개`,
  extUrlLastFetchedLabel: (when: string) => `업데이트: ${when}`,
  extUrlOpenHistoryBtn: "열기",
  extUrlRefreshBtn: "새로고침",
  extUrlSearchPlaceholder: "이름 또는 도메인 검색...",
  extUrlAllLangs: "모든 언어",
  extUrlFilterAll: "전체",
  extUrlFilterSafe: "일반",
  extUrlFilterAdult: "18+",
  extUrlNoMatchingSources: "일치하는 소스가 없습니다.",
  extUrlAlreadyAddedBadge: "추가됨",
  extUrlShowMoreBtn: (remaining: number) => `더 보기 (${remaining})`,
  extUrlSelectVisibleBtn: "표시 항목 선택",
  extUrlClearSelectionBtn: "선택 해제",
  extUrlAddSelectedBtn: (n: number) => `${n}개 추가`,
  extUrlImportedToast: (n: number) => `소스 ${n}개를 추가했습니다.`,
  extUrlHistoryDeletedToast: "기록을 삭제했습니다.",
  extUrlBinaryUnsupported:
    "직접 바이너리 패키지는 지원하지 않습니다. 확장 인덱스 URL을 붙여넣으세요.",
  readingNotifSection: "읽기 진행 알림",
  readingNotifEnableLabel: "읽기 진행 표시",
  readingNotifEnableDesc: "무음 알림으로 이어 읽기 또는 팝업 열기",
  readingNotifPrivacyLabel: "프라이버시 모드",
  readingNotifPrivacyDesc: "잠금 화면에서 민감한 제목과 표지 가리기",
  readingNotifPrivacyAuto: "자동",
  readingNotifPrivacyAlways: "항상",
  readingNotifPrivacyOff: "끄기",
  readingNotifChapterShort: "Ch.",
  readingNotifPageLabel: "페이지",
  readingNotifOpenPopupAction: "팝업으로 열기",
  readingNotifPrivacyTitle: "읽는 중",
  readingNotifPrivacySubtitle: "탭하여 이어 읽기",
};

const V13_TH: V13Dictionary = {
  extUrlPickerTitle: "เลือกแหล่งมังงะ",
  extUrlHistoryTitle: "ประวัติ URL ส่วนเสริม",
  extUrlHistoryCountLabel: (n: number) => `${n} รายการ`,
  extUrlSourceCountLabel: (n: number) => `${n} แหล่ง`,
  extUrlLastFetchedLabel: (when: string) => `อัปเดต ${when}`,
  extUrlOpenHistoryBtn: "เปิด",
  extUrlRefreshBtn: "รีเฟรช",
  extUrlSearchPlaceholder: "ค้นหาตามชื่อหรือโดเมน...",
  extUrlAllLangs: "ทุกภาษา",
  extUrlFilterAll: "ทั้งหมด",
  extUrlFilterSafe: "ทั่วไป",
  extUrlFilterAdult: "18+",
  extUrlNoMatchingSources: "ไม่พบแหล่งที่ตรงกัน",
  extUrlAlreadyAddedBadge: "เพิ่มแล้ว",
  extUrlShowMoreBtn: (remaining: number) => `แสดงเพิ่ม (${remaining})`,
  extUrlSelectVisibleBtn: "เลือกที่แสดง",
  extUrlClearSelectionBtn: "ล้าง",
  extUrlAddSelectedBtn: (n: number) => `เพิ่ม ${n} แหล่ง`,
  extUrlImportedToast: (n: number) => `เพิ่ม ${n} แหล่งแล้ว`,
  extUrlHistoryDeletedToast: "ลบรายการประวัติแล้ว",
  extUrlBinaryUnsupported:
    "ไม่รองรับแพ็กเกจไบนารีโดยตรง กรุณาวาง URL ดัชนีส่วนเสริมแทน",
  readingNotifSection: "การแจ้งเตือนความคืบหน้าการอ่าน",
  readingNotifEnableLabel: "แสดงความคืบหน้าการอ่าน",
  readingNotifEnableDesc: "การแจ้งเตือนแบบเงียบเพื่ออ่านต่อหรือเปิดหน้าต่างลอย",
  readingNotifPrivacyLabel: "โหมดความเป็นส่วนตัว",
  readingNotifPrivacyDesc: "ซ่อนชื่อเรื่องและภาพปกที่ละเอียดอ่อนบนหน้าจอล็อก",
  readingNotifPrivacyAuto: "อัตโนมัติ",
  readingNotifPrivacyAlways: "ตลอดเวลา",
  readingNotifPrivacyOff: "ปิด",
  readingNotifChapterShort: "ตอน",
  readingNotifPageLabel: "หน้า",
  readingNotifOpenPopupAction: "เปิดหน้าต่างลอย",
  readingNotifPrivacyTitle: "กำลังอ่านอยู่",
  readingNotifPrivacySubtitle: "แตะเพื่ออ่านต่อ",
};

const V13_DICTIONARIES: Record<Language, V13Dictionary> = {
  en: V13_EN,
  vi: V13_VI,
  zh: V13_ZH,
  ja: V13_JA,
  ru: V13_RU,
  ko: V13_KO,
  th: V13_TH,
};

export interface V14Dictionary {
  edgeScrollLabel: string;
  edgeScrollSpeedLabel: string;
  edgeGestureLabel: string;
}

const V14_EN: V14Dictionary = {
  edgeScrollLabel: "Hands-free scroll",
  edgeScrollSpeedLabel: "Hands-free scroll speed",
  edgeGestureLabel: "Edge tap & hold scroll",
};

const V14_VI: V14Dictionary = {
  edgeScrollLabel: "Lướt rảnh tay",
  edgeScrollSpeedLabel: "Tốc độ lướt rảnh tay",
  edgeGestureLabel: "Chạm & giữ viền để cuộn",
};

const V14_ZH: V14Dictionary = {
  edgeScrollLabel: "免手自动滚动",
  edgeScrollSpeedLabel: "自动滚动速度",
  edgeGestureLabel: "边缘点击与长按滚动",
};

const V14_JA: V14Dictionary = {
  edgeScrollLabel: "ハンズフリー自動スクロール",
  edgeScrollSpeedLabel: "自動スクロール速度",
  edgeGestureLabel: "画面端タップ・長押しスクロール",
};

const V14_RU: V14Dictionary = {
  edgeScrollLabel: "Автопрокрутка без рук",
  edgeScrollSpeedLabel: "Скорость автопрокрутки",
  edgeGestureLabel: "Касание и удержание краёв",
};

const V14_KO: V14Dictionary = {
  edgeScrollLabel: "핸즈프리 자동 스크롤",
  edgeScrollSpeedLabel: "자동 스크롤 속도",
  edgeGestureLabel: "가장자리 탭·길게 눌러 스크롤",
};

const V14_TH: V14Dictionary = {
  edgeScrollLabel: "เลื่อนอัตโนมัติแบบไม่ต้องแตะ",
  edgeScrollSpeedLabel: "ความเร็วเลื่อนอัตโนมัติ",
  edgeGestureLabel: "แตะและกดค้างขอบเพื่อเลื่อน",
};

const V14_DICTIONARIES: Record<Language, V14Dictionary> = {
  en: V14_EN,
  vi: V14_VI,
  zh: V14_ZH,
  ja: V14_JA,
  ru: V14_RU,
  ko: V14_KO,
  th: V14_TH,
};

export interface V15Dictionary {
  sidebarExpand: string;
  sidebarCollapse: string;

  mangaStatusOngoing: string;
  mangaStatusCompleted: string;
  mangaStatusHiatus: string;
  mangaStatusCancelled: string;
  errMangaDetailsLoadFailed: string;

  diagFailedUrlLabel: string;
  diagResolvedUrlLabel: string;
  diagChapterUrlLabel: string;
  diagStageLabel: string;
  diagApiErrorLabel: string;
  diagNoAdditionalDetail: string;
  diagSourceReportPrefix: string;
  errTechStrategyStats: (candidates: number, validated: number, durationMs: number) => string;

  rtmagaBackupFormatVersion: (ver: number) => string;
  rtmagaBackupUncompressedSize: (size: string) => string;
  tachibkMatchedLocalCount: (n: number) => string;

  proxyTogglePasswordVisibility: string;
  proxyUnknownError: string;
  netAccountIdPlaceholder: string;
  netNextDnsProfileIdLabel: string;
  netProfileDefault: string;
  netProfileUnfiltered: string;
  netProfileDefaultUnfiltered: string;
  netProfileMalware: string;
  netProfileMalwareRecommended: string;
  netProfileFamily: string;
  netProfileAdblock: string;
  netProfileBase: string;
  netProfileCustom: string;


  hoursShort: (h: number) => string;

  aiPillCompactQuick: string;
  aiPillCompactQuickAuto: string;

  sourceEngineBuiltin: string;
  sourceEngineGallery: string;
  sourceEngineBrowser: string;
  sourceEngineAuto: string;

  cbzFilterAll: string;
  cbzFilterBackups: string;
  cbzFilterArchives: string;
  cbzFilterDocs: string;
  cbzFilterImages: string;
  a11yLocalAiBackendLabel: string;
  a11yLocalAiBackendAuto: string;
  a11yLocalAiBackendCpu: string;
  a11yLocalAiBackendVulkan: string;
}

const V15_EN: V15Dictionary = {
  sidebarExpand: "Expand sidebar",
  sidebarCollapse: "Collapse sidebar",

  mangaStatusOngoing: "Ongoing",
  mangaStatusCompleted: "Completed",
  mangaStatusHiatus: "On Hiatus",
  mangaStatusCancelled: "Cancelled",
  errMangaDetailsLoadFailed: "Could not load manga details.",

  diagFailedUrlLabel: "Failed URL",
  diagResolvedUrlLabel: "Resolved URL",
  diagChapterUrlLabel: "Chapter URL",
  diagStageLabel: "Stage",
  diagApiErrorLabel: "API Error",
  diagNoAdditionalDetail: "(No additional details)",
  diagSourceReportPrefix: "Source",
  errTechStrategyStats: (candidates, validated, durationMs) =>
    `${candidates} found, ${validated} valid (${durationMs} ms)`,

  rtmagaBackupFormatVersion: (ver) => `format v${ver}`,
  rtmagaBackupUncompressedSize: (size) => `${size} uncompressed`,
  tachibkMatchedLocalCount: (n) => `${n} local`,

  proxyTogglePasswordVisibility: "Toggle password visibility",
  proxyUnknownError: "Unknown error",
  netAccountIdPlaceholder: "e.g. a1b2c3",
  netNextDnsProfileIdLabel: "NextDNS Profile ID",
  netProfileDefault: "Default",
  netProfileUnfiltered: "Unfiltered",
  netProfileDefaultUnfiltered: "Default (Unfiltered)",
  netProfileMalware: "Malware Protection",
  netProfileMalwareRecommended: "Malware Blocking (Recommended)",
  netProfileFamily: "Family Protection",
  netProfileAdblock: "Ad & Tracker Blocking",
  netProfileBase: "Ads + Trackers + Malware",
  netProfileCustom: "Custom Profile",


  hoursShort: (h) => `${h}h`,

  aiPillCompactQuick: "QT",
  aiPillCompactQuickAuto: "QT*",

  sourceEngineBuiltin: "Built-in",
  sourceEngineGallery: "Gallery",
  sourceEngineBrowser: "Browser",
  sourceEngineAuto: "Auto",

  cbzFilterAll: "All Supported Comics, Images & Backups",
  cbzFilterBackups: "External Backups (TACHIBK, PROTO.GZ)",
  cbzFilterArchives: "Comic Archives (CBZ, CBR, CB7, CBT, ZIP, RAR, 7z, TAR)",
  cbzFilterDocs: "Ebooks & Documents (EPUB, PDF)",
  cbzFilterImages: "Images (JPG, PNG, WebP, AVIF, GIF, BMP)",
  a11yLocalAiBackendLabel: "Inference Backend",
  a11yLocalAiBackendAuto: "Auto",
  a11yLocalAiBackendCpu: "CPU",
  a11yLocalAiBackendVulkan: "Vulkan",
};

const V15_VI: V15Dictionary = {
  sidebarExpand: "Mở rộng thanh bên",
  sidebarCollapse: "Thu gọn thanh bên",

  mangaStatusOngoing: "Đang tiến hành",
  mangaStatusCompleted: "Đã hoàn thành",
  mangaStatusHiatus: "Tạm ngưng",
  mangaStatusCancelled: "Đã hủy",
  errMangaDetailsLoadFailed: "Không thể tải thông tin chi tiết của truyện.",

  diagFailedUrlLabel: "URL lỗi",
  diagResolvedUrlLabel: "URL đích",
  diagChapterUrlLabel: "URL chương",
  diagStageLabel: "Giai đoạn",
  diagApiErrorLabel: "Lỗi API",
  diagNoAdditionalDetail: "(Không có thông tin bổ sung)",
  diagSourceReportPrefix: "Nguồn",
  errTechStrategyStats: (candidates, validated, durationMs) =>
    `${candidates} tìm thấy, ${validated} hợp lệ (${durationMs} ms)`,

  rtmagaBackupFormatVersion: (ver) => `định dạng v${ver}`,
  rtmagaBackupUncompressedSize: (size) => `${size} chưa nén`,
  tachibkMatchedLocalCount: (n) => `${n} cục bộ`,

  proxyTogglePasswordVisibility: "Hiện hoặc ẩn mật khẩu",
  proxyUnknownError: "Lỗi không xác định",
  netAccountIdPlaceholder: "vd: a1b2c3",
  netNextDnsProfileIdLabel: "Mã hồ sơ NextDNS",
  netProfileDefault: "Mặc định",
  netProfileUnfiltered: "Không lọc",
  netProfileDefaultUnfiltered: "Mặc định (Không lọc)",
  netProfileMalware: "Chống mã độc",
  netProfileMalwareRecommended: "Chặn mã độc (Khuyên dùng)",
  netProfileFamily: "Bảo vệ gia đình",
  netProfileAdblock: "Chặn quảng cáo & theo dõi",
  netProfileBase: "Quảng cáo + Theo dõi + Mã độc",
  netProfileCustom: "Hồ sơ tùy chỉnh",


  hoursShort: (h) => `${h} giờ`,

  aiPillCompactQuick: "Dịch",
  aiPillCompactQuickAuto: "Dịch*",

  sourceEngineBuiltin: "Tích hợp sẵn",
  sourceEngineGallery: "Thư viện ảnh",
  sourceEngineBrowser: "Trình duyệt",
  sourceEngineAuto: "Tự động",

  cbzFilterAll: "Tất cả truyện, hình ảnh & sao lưu hỗ trợ",
  cbzFilterBackups: "Bản sao lưu ngoài (TACHIBK, PROTO.GZ)",
  cbzFilterArchives: "Tệp nén truyện (CBZ, CBR, CB7, CBT, ZIP, RAR, 7z, TAR)",
  cbzFilterDocs: "Sách điện tử & Tài liệu (EPUB, PDF)",
  cbzFilterImages: "Hình ảnh (JPG, PNG, WebP, AVIF, GIF, BMP)",
  a11yLocalAiBackendLabel: "Bộ xử lý AI cục bộ",
  a11yLocalAiBackendAuto: "Tự động",
  a11yLocalAiBackendCpu: "CPU",
  a11yLocalAiBackendVulkan: "Vulkan",
};

const V15_ZH: V15Dictionary = {
  sidebarExpand: "展开侧边栏",
  sidebarCollapse: "收起侧边栏",

  mangaStatusOngoing: "连载中",
  mangaStatusCompleted: "已完结",
  mangaStatusHiatus: "休刊中",
  mangaStatusCancelled: "已取消",
  errMangaDetailsLoadFailed: "无法加载漫画详情。",

  diagFailedUrlLabel: "失败 URL",
  diagResolvedUrlLabel: "解析后 URL",
  diagChapterUrlLabel: "章节 URL",
  diagStageLabel: "阶段",
  diagApiErrorLabel: "API 错误",
  diagNoAdditionalDetail: "（无附加详情）",
  diagSourceReportPrefix: "来源",
  errTechStrategyStats: (candidates, validated, durationMs) =>
    `发现 ${candidates}，有效 ${validated}（${durationMs} ms）`,

  rtmagaBackupFormatVersion: (ver) => `格式 v${ver}`,
  rtmagaBackupUncompressedSize: (size) => `未压缩 ${size}`,
  tachibkMatchedLocalCount: (n) => `${n} 本地`,

  proxyTogglePasswordVisibility: "切换密码可见性",
  proxyUnknownError: "未知错误",
  netAccountIdPlaceholder: "例如 a1b2c3",
  netNextDnsProfileIdLabel: "NextDNS 配置 ID",
  netProfileDefault: "默认",
  netProfileUnfiltered: "不过滤",
  netProfileDefaultUnfiltered: "默认（不过滤）",
  netProfileMalware: "恶意软件防护",
  netProfileMalwareRecommended: "拦截恶意软件（推荐）",
  netProfileFamily: "家庭保护",
  netProfileAdblock: "拦截广告与追踪",
  netProfileBase: "广告 + 追踪 + 恶意软件",
  netProfileCustom: "自定义配置",


  hoursShort: (h) => `${h} 小时`,

  aiPillCompactQuick: "快译",
  aiPillCompactQuickAuto: "快译*",

  sourceEngineBuiltin: "内置",
  sourceEngineGallery: "图库",
  sourceEngineBrowser: "浏览器",
  sourceEngineAuto: "自动",

  cbzFilterAll: "所有支持的漫画、图片和备份",
  cbzFilterBackups: "外部备份 (TACHIBK, PROTO.GZ)",
  cbzFilterArchives: "漫画压缩包 (CBZ, CBR, CB7, CBT, ZIP, RAR, 7z, TAR)",
  cbzFilterDocs: "电子书与文档 (EPUB, PDF)",
  cbzFilterImages: "图片 (JPG, PNG, WebP, AVIF, GIF, BMP)",
  a11yLocalAiBackendLabel: "推理后端",
  a11yLocalAiBackendAuto: "自动",
  a11yLocalAiBackendCpu: "CPU",
  a11yLocalAiBackendVulkan: "Vulkan",
};

const V15_JA: V15Dictionary = {
  sidebarExpand: "サイドバーを展開",
  sidebarCollapse: "サイドバーを折りたたむ",

  mangaStatusOngoing: "連載中",
  mangaStatusCompleted: "完結済み",
  mangaStatusHiatus: "休載中",
  mangaStatusCancelled: "打ち切り",
  errMangaDetailsLoadFailed: "作品の情報を読み込めませんでした。",

  diagFailedUrlLabel: "失敗した URL",
  diagResolvedUrlLabel: "解決後の URL",
  diagChapterUrlLabel: "チャプター URL",
  diagStageLabel: "ステージ",
  diagApiErrorLabel: "API エラー",
  diagNoAdditionalDetail: "（追加情報なし）",
  diagSourceReportPrefix: "ソース",
  errTechStrategyStats: (candidates, validated, durationMs) =>
    `候補 ${candidates}、有効 ${validated} (${durationMs} ms)`,

  rtmagaBackupFormatVersion: (ver) => `形式 v${ver}`,
  rtmagaBackupUncompressedSize: (size) => `非圧縮 ${size}`,
  tachibkMatchedLocalCount: (n) => `ローカル ${n}`,

  proxyTogglePasswordVisibility: "パスワード表示切替",
  proxyUnknownError: "不明なエラー",
  netAccountIdPlaceholder: "例: a1b2c3",
  netNextDnsProfileIdLabel: "NextDNS プロファイル ID",
  netProfileDefault: "標準",
  netProfileUnfiltered: "フィルタなし",
  netProfileDefaultUnfiltered: "標準（フィルタなし）",
  netProfileMalware: "マルウェア対策",
  netProfileMalwareRecommended: "マルウェアブロック（推奨）",
  netProfileFamily: "ファミリー保護",
  netProfileAdblock: "広告・トラッカー遮断",
  netProfileBase: "広告 + トラッカー + マルウェア",
  netProfileCustom: "カスタムプロファイル",


  hoursShort: (h) => `${h}時間`,

  aiPillCompactQuick: "翻訳",
  aiPillCompactQuickAuto: "翻訳*",

  sourceEngineBuiltin: "内蔵",
  sourceEngineGallery: "ギャラリー",
  sourceEngineBrowser: "ブラウザ",
  sourceEngineAuto: "自動",

  cbzFilterAll: "対応コミック・画像・バックアップすべて",
  cbzFilterBackups: "外部バックアップ (TACHIBK, PROTO.GZ)",
  cbzFilterArchives: "コミックアーカイブ (CBZ, CBR, CB7, CBT, ZIP, RAR, 7z, TAR)",
  cbzFilterDocs: "電子書籍・文書 (EPUB, PDF)",
  cbzFilterImages: "画像 (JPG, PNG, WebP, AVIF, GIF, BMP)",
  a11yLocalAiBackendLabel: "推論バックエンド",
  a11yLocalAiBackendAuto: "自動",
  a11yLocalAiBackendCpu: "CPU",
  a11yLocalAiBackendVulkan: "Vulkan",
};

const V15_RU: V15Dictionary = {
  sidebarExpand: "Развернуть боковую панель",
  sidebarCollapse: "Свернуть боковую панель",

  mangaStatusOngoing: "Выходит",
  mangaStatusCompleted: "Завершено",
  mangaStatusHiatus: "Пауза",
  mangaStatusCancelled: "Отменено",
  errMangaDetailsLoadFailed: "Не удалось загрузить сведения о манге.",

  diagFailedUrlLabel: "Ошибка URL",
  diagResolvedUrlLabel: "Итоговый URL",
  diagChapterUrlLabel: "URL главы",
  diagStageLabel: "Этап",
  diagApiErrorLabel: "Ошибка API",
  diagNoAdditionalDetail: "(Нет дополнительных сведений)",
  diagSourceReportPrefix: "Источник",
  errTechStrategyStats: (candidates, validated, durationMs) =>
    `найдено ${candidates}, проверено ${validated} (${durationMs} мс)`,

  rtmagaBackupFormatVersion: (ver) => `формат v${ver}`,
  rtmagaBackupUncompressedSize: (size) => `${size} без сжатия`,
  tachibkMatchedLocalCount: (n) => `${n} локально`,

  proxyTogglePasswordVisibility: "Показать или скрыть пароль",
  proxyUnknownError: "Неизвестная ошибка",
  netAccountIdPlaceholder: "напр. a1b2c3",
  netNextDnsProfileIdLabel: "ID профиля NextDNS",
  netProfileDefault: "По умолчанию",
  netProfileUnfiltered: "Без фильтрации",
  netProfileDefaultUnfiltered: "По умолчанию (без фильтрации)",
  netProfileMalware: "Защита от вредоносных сайтов",
  netProfileMalwareRecommended: "Блокировка угроз (рекомендуется)",
  netProfileFamily: "Семейная защита",
  netProfileAdblock: "Блокировка рекламы и трекеров",
  netProfileBase: "Реклама + Трекеры + Угрозы",
  netProfileCustom: "Пользовательский профиль",


  hoursShort: (h) => `${h} ч`,

  aiPillCompactQuick: "БП",
  aiPillCompactQuickAuto: "БП*",

  sourceEngineBuiltin: "Встроенный",
  sourceEngineGallery: "Галерея",
  sourceEngineBrowser: "Браузер",
  sourceEngineAuto: "Авто",

  cbzFilterAll: "Все поддерживаемые комиксы, изображения и копии",
  cbzFilterBackups: "Внешние резервные копии (TACHIBK, PROTO.GZ)",
  cbzFilterArchives: "Архивы комиксов (CBZ, CBR, CB7, CBT, ZIP, RAR, 7z, TAR)",
  cbzFilterDocs: "Электронные книги и документы (EPUB, PDF)",
  cbzFilterImages: "Изображения (JPG, PNG, WebP, AVIF, GIF, BMP)",
  a11yLocalAiBackendLabel: "Бэкенд ИИ",
  a11yLocalAiBackendAuto: "Авто",
  a11yLocalAiBackendCpu: "CPU",
  a11yLocalAiBackendVulkan: "Vulkan",
};

const V15_KO: V15Dictionary = {
  sidebarExpand: "사이드바 펼치기",
  sidebarCollapse: "사이드바 접기",

  mangaStatusOngoing: "연재 중",
  mangaStatusCompleted: "완결",
  mangaStatusHiatus: "휴재",
  mangaStatusCancelled: "연재 중단",
  errMangaDetailsLoadFailed: "작품 정보를 불러올 수 없습니다.",

  diagFailedUrlLabel: "실패 URL",
  diagResolvedUrlLabel: "최종 URL",
  diagChapterUrlLabel: "회차 URL",
  diagStageLabel: "단계",
  diagApiErrorLabel: "API 오류",
  diagNoAdditionalDetail: "(추가 세부 정보 없음)",
  diagSourceReportPrefix: "소스",
  errTechStrategyStats: (candidates, validated, durationMs) =>
    `후보 ${candidates}, 유효 ${validated} (${durationMs} ms)`,

  rtmagaBackupFormatVersion: (ver) => `형식 v${ver}`,
  rtmagaBackupUncompressedSize: (size) => `압축 해제 ${size}`,
  tachibkMatchedLocalCount: (n) => `로컬 ${n}`,

  proxyTogglePasswordVisibility: "비밀번호 표시 전환",
  proxyUnknownError: "알 수 없는 오류",
  netAccountIdPlaceholder: "예: a1b2c3",
  netNextDnsProfileIdLabel: "NextDNS 프로필 ID",
  netProfileDefault: "기본값",
  netProfileUnfiltered: "필터 없음",
  netProfileDefaultUnfiltered: "기본값 (필터 없음)",
  netProfileMalware: "악성코드 차단",
  netProfileMalwareRecommended: "악성코드 차단 (권장)",
  netProfileFamily: "가족 보호",
  netProfileAdblock: "광고 및 추적 차단",
  netProfileBase: "광고 + 추적 + 악성코드",
  netProfileCustom: "사용자 지정 프로필",


  hoursShort: (h) => `${h}시간`,

  aiPillCompactQuick: "번역",
  aiPillCompactQuickAuto: "번역*",

  sourceEngineBuiltin: "내장",
  sourceEngineGallery: "갤러리",
  sourceEngineBrowser: "브라우저",
  sourceEngineAuto: "자동",

  cbzFilterAll: "지원되는 모든 만화, 이미지 및 백업",
  cbzFilterBackups: "외부 백업 (TACHIBK, PROTO.GZ)",
  cbzFilterArchives: "만화 압축 파일 (CBZ, CBR, CB7, CBT, ZIP, RAR, 7z, TAR)",
  cbzFilterDocs: "전자책 및 문서 (EPUB, PDF)",
  cbzFilterImages: "이미지 (JPG, PNG, WebP, AVIF, GIF, BMP)",
  a11yLocalAiBackendLabel: "추론 백엔드",
  a11yLocalAiBackendAuto: "자동",
  a11yLocalAiBackendCpu: "CPU",
  a11yLocalAiBackendVulkan: "Vulkan",
};

const V15_TH: V15Dictionary = {
  sidebarExpand: "ขยายแถบด้านข้าง",
  sidebarCollapse: "ย่อแถบด้านข้าง",

  mangaStatusOngoing: "กำลังเผยแพร่",
  mangaStatusCompleted: "จบแล้ว",
  mangaStatusHiatus: "พักชั่วคราว",
  mangaStatusCancelled: "ยกเลิกแล้ว",
  errMangaDetailsLoadFailed: "ไม่สามารถโหลดรายละเอียดมังงะได้",

  diagFailedUrlLabel: "URL ที่ล้มเหลว",
  diagResolvedUrlLabel: "URL ปลายทาง",
  diagChapterUrlLabel: "URL ตอน",
  diagStageLabel: "ขั้นตอน",
  diagApiErrorLabel: "ข้อผิดพลาด API",
  diagNoAdditionalDetail: "(ไม่มีรายละเอียดเพิ่มเติม)",
  diagSourceReportPrefix: "แหล่งที่มา",
  errTechStrategyStats: (candidates, validated, durationMs) =>
    `พบ ${candidates}, ใช้งานได้ ${validated} (${durationMs} ms)`,

  rtmagaBackupFormatVersion: (ver) => `รูปแบบ v${ver}`,
  rtmagaBackupUncompressedSize: (size) => `${size} ไม่บีบอัด`,
  tachibkMatchedLocalCount: (n) => `${n} ในเครื่อง`,

  proxyTogglePasswordVisibility: "แสดงหรือซ่อนรหัสผ่าน",
  proxyUnknownError: "ข้อผิดพลาดที่ไม่ทราบสาเหตุ",
  netAccountIdPlaceholder: "เช่น a1b2c3",
  netNextDnsProfileIdLabel: "รหัสโปรไฟล์ NextDNS",
  netProfileDefault: "ค่าเริ่มต้น",
  netProfileUnfiltered: "ไม่กรอง",
  netProfileDefaultUnfiltered: "ค่าเริ่มต้น (ไม่กรอง)",
  netProfileMalware: "ป้องกันมัลแวร์",
  netProfileMalwareRecommended: "บล็อกมัลแวร์ (แนะนำ)",
  netProfileFamily: "ปกป้องครอบครัว",
  netProfileAdblock: "บล็อกโฆษณาและตัวติดตาม",
  netProfileBase: "โฆษณา + ตัวติดตาม + มัลแวร์",
  netProfileCustom: "โปรไฟล์กำหนดเอง",


  hoursShort: (h) => `${h} ชม.`,

  aiPillCompactQuick: "แปล",
  aiPillCompactQuickAuto: "แปล*",

  sourceEngineBuiltin: "ในตัว",
  sourceEngineGallery: "แกลเลอรี",
  sourceEngineBrowser: "เบราว์เซอร์",
  sourceEngineAuto: "อัตโนมัติ",

  cbzFilterAll: "การ์ตูน รูปภาพ และไฟล์สำรองทั้งหมดที่รองรับ",
  cbzFilterBackups: "ไฟล์สำรองภายนอก (TACHIBK, PROTO.GZ)",
  cbzFilterArchives: "ไฟล์บีบอัดการ์ตูน (CBZ, CBR, CB7, CBT, ZIP, RAR, 7z, TAR)",
  cbzFilterDocs: "อีบุ๊กและเอกสาร (EPUB, PDF)",
  cbzFilterImages: "รูปภาพ (JPG, PNG, WebP, AVIF, GIF, BMP)",
  a11yLocalAiBackendLabel: "ตัวประมวลผล AI",
  a11yLocalAiBackendAuto: "อัตโนมัติ",
  a11yLocalAiBackendCpu: "CPU",
  a11yLocalAiBackendVulkan: "Vulkan",
};

const V15_DICTIONARIES: Record<Language, V15Dictionary> = {
  en: V15_EN,
  vi: V15_VI,
  zh: V15_ZH,
  ja: V15_JA,
  ru: V15_RU,
  ko: V15_KO,
  th: V15_TH,
};

const ACCENT_PRESET_LABELS: Record<Language, Record<string, string>> = {
  en: {
    Crimson: "Crimson",
    Cobalt: "Cobalt",
    Teal: "Teal",
    Emerald: "Emerald",
    Violet: "Violet",
    Amber: "Amber",
    Tangerine: "Tangerine",
    Azure: "Azure",
    Rose: "Rose",
    Sky: "Sky",
    Mint: "Mint",
    Jade: "Jade",
    Lavender: "Lavender",
    Gold: "Gold",
    Coral: "Coral",
    Cyan: "Cyan",
  },
  vi: {
    Crimson: "Đỏ thẫm",
    Cobalt: "Xanh coban",
    Teal: "Xanh mòng két",
    Emerald: "Xanh ngọc lục bảo",
    Violet: "Tím đậm",
    Amber: "Hổ phách",
    Tangerine: "Cam quýt",
    Azure: "Xanh thiên thanh",
    Rose: "Hồng đậm",
    Sky: "Xanh da trời",
    Mint: "Xanh bạc hà",
    Jade: "Xanh ngọc bích",
    Lavender: "Tím oải hương",
    Gold: "Vàng kim",
    Coral: "Cam san hô",
    Cyan: "Xanh lơ",
  },
  zh: {
    Crimson: "绯红",
    Cobalt: "钴蓝",
    Teal: "青绿",
    Emerald: "翠绿",
    Violet: "紫罗兰",
    Amber: "琥珀",
    Tangerine: "橘橙",
    Azure: "天蓝",
    Rose: "玫瑰红",
    Sky: "晴空蓝",
    Mint: "薄荷绿",
    Jade: "翡翠绿",
    Lavender: "薰衣草紫",
    Gold: "流金",
    Coral: "珊瑚橙",
    Cyan: "青色",
  },
  ja: {
    Crimson: "クリムゾン",
    Cobalt: "コバルト",
    Teal: "ティール",
    Emerald: "エメラルド",
    Violet: "バイオレット",
    Amber: "アンバー",
    Tangerine: "タンジェリン",
    Azure: "アジュール",
    Rose: "ローズ",
    Sky: "スカイ",
    Mint: "ミント",
    Jade: "ジェイド",
    Lavender: "ラベンダー",
    Gold: "ゴールド",
    Coral: "コーラル",
    Cyan: "シアン",
  },
  ru: {
    Crimson: "Малиновый",
    Cobalt: "Кобальтовый",
    Teal: "Бирюзовый",
    Emerald: "Изумрудный",
    Violet: "Фиолетовый",
    Amber: "Янтарный",
    Tangerine: "Мандариновый",
    Azure: "Лазурный",
    Rose: "Розовый",
    Sky: "Небесный",
    Mint: "Мятный",
    Jade: "Нефритовый",
    Lavender: "Лавандовый",
    Gold: "Золотой",
    Coral: "Коралловый",
    Cyan: "Голубой",
  },
  ko: {
    Crimson: "크림슨",
    Cobalt: "코발트",
    Teal: "틸",
    Emerald: "에메랄드",
    Violet: "바이올렛",
    Amber: "앰버",
    Tangerine: "탠저린",
    Azure: "애저",
    Rose: "로즈",
    Sky: "스카이",
    Mint: "민트",
    Jade: "제이드",
    Lavender: "라벤더",
    Gold: "골드",
    Coral: "코랄",
    Cyan: "시안",
  },
  th: {
    Crimson: "แดงเข้ม",
    Cobalt: "น้ำเงินโคบอลต์",
    Teal: "เขียวน้ำทะเล",
    Emerald: "เขียวมรกต",
    Violet: "ม่วงเข้ม",
    Amber: "เหลืองอำพัน",
    Tangerine: "ส้มสด",
    Azure: "ฟ้าคราม",
    Rose: "ชมพูกุหลาบ",
    Sky: "ฟ้าอ่อน",
    Mint: "เขียวมิ้นต์",
    Jade: "เขียวหยก",
    Lavender: "ม่วงลาเวนเดอร์",
    Gold: "ทอง",
    Coral: "ส้มปะการัง",
    Cyan: "ฟ้าอมเขียว",
  },
};

export function localizeAccentPreset(label: string, lang: Language): string {
  return ACCENT_PRESET_LABELS[lang]?.[label] ?? ACCENT_PRESET_LABELS.en[label] ?? label;
}

export function localizeMangaStatus(
  rawStatus: string | null | undefined,
  t: FullDictionary
): string | null {
  const trimmed = rawStatus?.trim();
  if (!trimmed) return null;
  const norm = trimmed.toLowerCase().replace(/[\s_-]+/g, " ");
  if (
    norm === "ongoing" ||
    norm === "publishing" ||
    norm === "in progress" ||
    norm === "updating" ||
    norm === "releasing" ||
    norm === "đang tiến hành" ||
    norm === "đang cập nhật" ||
    norm === "đang ra"
  ) {
    return t.mangaStatusOngoing;
  }
  if (
    norm === "completed" ||
    norm === "complete" ||
    norm === "finished" ||
    norm === "full" ||
    norm === "đã hoàn thành" ||
    norm === "hoàn thành"
  ) {
    return t.mangaStatusCompleted;
  }
  if (norm === "hiatus" || norm === "on hiatus" || norm === "paused" || norm === "tạm ngưng") {
    return t.mangaStatusHiatus;
  }
  if (
    norm === "cancelled" ||
    norm === "canceled" ||
    norm === "dropped" ||
    norm === "discontinued" ||
    norm === "đã hủy"
  ) {
    return t.mangaStatusCancelled;
  }
  return trimmed;
}

export function localizeDohProfileLabel(
  providerId: string,
  profileId: string,
  fallbackLabel: string,
  t: FullDictionary
): string {
  if (providerId === "cloudflare" && profileId === "default") return `${t.netProfileDefault} (1.1.1.1)`;
  if (providerId === "google" && profileId === "default") return `${t.netProfileDefault} (8.8.8.8)`;
  if (providerId === "quad9" && profileId === "malware") return t.netProfileMalwareRecommended;
  switch (profileId) {
    case "default":
      return t.netProfileDefault;
    case "unfiltered":
    case "p0":
      return t.netProfileUnfiltered;
    case "malware":
    case "p1":
      return t.netProfileMalware;
    case "family":
      return t.netProfileFamily;
    case "adblock":
    case "p2":
      return t.netProfileAdblock;
    case "base":
      return t.netProfileBase;
    case "custom":
      return t.netProfileCustom;
    default:
      return fallbackLabel;
  }
}

interface V16Dictionary {
  bgChooseTitle: string;
  bgChooseBtn: string;
  bgRemoveBtn: string;
  bgBlurLightLabel: string;
  bgBlurDarkLabel: string;
  bgVideoMutedLabel: string;
  bgWarningTitle: string;
  bgWarningMessage: string;
  bgWarningContinue: string;
  bgCropTitle: string;
  bgCropApply: string;
  bgCropZoomLabel: string;
  bgUnsupportedError: string;
  bgSizeExceededError: string;
  bgAppliedToast: string;
  bgRemovedToast: string;
  bgTypeImage: string;
  bgTypeVideo: string;
  bgTypeNone: string;
}

const V16_EN: V16Dictionary = {
  bgChooseTitle: "Choose background",
  bgChooseBtn: "Choose photo / video",
  bgRemoveBtn: "Remove background",
  bgBlurLightLabel: "Blur (Light mode)",
  bgBlurDarkLabel: "Blur (Dark mode)",
  bgVideoMutedLabel: "Mute video",
  bgWarningTitle: "Performance warning",
  bgWarningMessage: "May affect experience",
  bgWarningContinue: "Continue",
  bgCropTitle: "Crop background",
  bgCropApply: "Apply",
  bgCropZoomLabel: "Zoom",
  bgUnsupportedError:
    "Only common image (JPG, PNG, WebP, AVIF, HEIC) and video (MP4, WebM, MOV, MKV) formats are supported. GIF is not supported.",
  bgSizeExceededError: "File exceeds the 200 MB limit.",
  bgAppliedToast: "Background updated.",
  bgRemovedToast: "Background removed.",
  bgTypeImage: "Image",
  bgTypeVideo: "Video",
  bgTypeNone: "Default",
};

const V16_VI: V16Dictionary = {
  bgChooseTitle: "Chọn hình nền",
  bgChooseBtn: "Chọn ảnh / video",
  bgRemoveBtn: "Xóa hình nền",
  bgBlurLightLabel: "Độ mờ (Chế độ sáng)",
  bgBlurDarkLabel: "Độ mờ (Chế độ tối)",
  bgVideoMutedLabel: "Tắt tiếng video",
  bgWarningTitle: "Cảnh báo hiệu năng",
  bgWarningMessage: "Có thể làm ảnh hưởng trải nghiệm",
  bgWarningContinue: "Tiếp tục",
  bgCropTitle: "Cắt ảnh nền",
  bgCropApply: "Áp dụng",
  bgCropZoomLabel: "Thu phóng",
  bgUnsupportedError:
    "Chỉ hỗ trợ định dạng ảnh (JPG, PNG, WebP, AVIF, HEIC) và video phổ biến (MP4, WebM, MOV, MKV), không hỗ trợ GIF.",
  bgSizeExceededError: "Tệp vượt quá giới hạn tối đa 200 MB.",
  bgAppliedToast: "Đã cập nhật hình nền.",
  bgRemovedToast: "Đã xóa hình nền.",
  bgTypeImage: "Ảnh nền",
  bgTypeVideo: "Video nền",
  bgTypeNone: "Mặc định",
};

const V16_ZH: V16Dictionary = {
  bgChooseTitle: "选择背景",
  bgChooseBtn: "选择图片 / 视频",
  bgRemoveBtn: "移除背景",
  bgBlurLightLabel: "模糊度（浅色模式）",
  bgBlurDarkLabel: "模糊度（深色模式）",
  bgVideoMutedLabel: "视频静音",
  bgWarningTitle: "性能提示",
  bgWarningMessage: "可能会影响使用体验",
  bgWarningContinue: "继续",
  bgCropTitle: "裁剪背景图片",
  bgCropApply: "应用",
  bgCropZoomLabel: "缩放",
  bgUnsupportedError:
    "仅支持常见图片（JPG、PNG、WebP、AVIF、HEIC）和视频（MP4、WebM、MOV、MKV）格式，不支持 GIF。",
  bgSizeExceededError: "文件超过 200 MB 上限。",
  bgAppliedToast: "背景已更新。",
  bgRemovedToast: "已恢复默认背景。",
  bgTypeImage: "图片",
  bgTypeVideo: "视频",
  bgTypeNone: "默认",
};

const V16_JA: V16Dictionary = {
  bgChooseTitle: "背景を選択",
  bgChooseBtn: "画像 / 動画を選択",
  bgRemoveBtn: "背景を削除",
  bgBlurLightLabel: "ぼかし（ライト）",
  bgBlurDarkLabel: "ぼかし（ダーク）",
  bgVideoMutedLabel: "動画をミュート",
  bgWarningTitle: "パフォーマンス警告",
  bgWarningMessage: "動作や体験に影響する可能性があります",
  bgWarningContinue: "続行",
  bgCropTitle: "背景画像をトリミング",
  bgCropApply: "適用",
  bgCropZoomLabel: "ズーム",
  bgUnsupportedError:
    "一般的な画像（JPG、PNG、WebP、AVIF、HEIC）および動画（MP4、WebM、MOV、MKV）形式のみ対応しています。GIF は非対応です。",
  bgSizeExceededError: "ファイルサイズが 200 MB の上限を超えています。",
  bgAppliedToast: "背景を更新しました。",
  bgRemovedToast: "背景を削除しました。",
  bgTypeImage: "画像",
  bgTypeVideo: "動画",
  bgTypeNone: "デフォルト",
};

const V16_RU: V16Dictionary = {
  bgChooseTitle: "Выбрать фон",
  bgChooseBtn: "Выбрать фото / видео",
  bgRemoveBtn: "Удалить фон",
  bgBlurLightLabel: "Размытие (светлая тема)",
  bgBlurDarkLabel: "Размытие (тёмная тема)",
  bgVideoMutedLabel: "Без звука",
  bgWarningTitle: "Предупреждение",
  bgWarningMessage: "Может повлиять на плавность работы",
  bgWarningContinue: "Продолжить",
  bgCropTitle: "Обрезка фона",
  bgCropApply: "Применить",
  bgCropZoomLabel: "Масштаб",
  bgUnsupportedError:
    "Поддерживаются только популярные форматы изображений (JPG, PNG, WebP, AVIF, HEIC) и видео (MP4, WebM, MOV, MKV). GIF не поддерживается.",
  bgSizeExceededError: "Размер файла превышает лимит 200 МБ.",
  bgAppliedToast: "Фон обновлён.",
  bgRemovedToast: "Фон удалён.",
  bgTypeImage: "Изображение",
  bgTypeVideo: "Видео",
  bgTypeNone: "По умолчанию",
};

const V16_KO: V16Dictionary = {
  bgChooseTitle: "배경 선택",
  bgChooseBtn: "사진 / 동영상 선택",
  bgRemoveBtn: "배경 제거",
  bgBlurLightLabel: "흐림 효과 (라이트 모드)",
  bgBlurDarkLabel: "흐림 효과 (다크 모드)",
  bgVideoMutedLabel: "동영상 음소거",
  bgWarningTitle: "성능 경고",
  bgWarningMessage: "사용 경험에 영향을 줄 수 있습니다",
  bgWarningContinue: "계속",
  bgCropTitle: "배경 이미지 자르기",
  bgCropApply: "적용",
  bgCropZoomLabel: "확대/축소",
  bgUnsupportedError:
    "일반 이미지(JPG, PNG, WebP, AVIF, HEIC) 및 동영상(MP4, WebM, MOV, MKV) 형식만 지원합니다. GIF는 지원하지 않습니다.",
  bgSizeExceededError: "파일 크기가 200 MB 제한을 초과했습니다.",
  bgAppliedToast: "배경이 업데이트되었습니다.",
  bgRemovedToast: "배경이 제거되었습니다.",
  bgTypeImage: "이미지",
  bgTypeVideo: "동영상",
  bgTypeNone: "기본값",
};

const V16_TH: V16Dictionary = {
  bgChooseTitle: "เลือกพื้นหลัง",
  bgChooseBtn: "เลือกรูปภาพ / วิดีโอ",
  bgRemoveBtn: "ลบพื้นหลัง",
  bgBlurLightLabel: "ความเบลอ (โหมดสว่าง)",
  bgBlurDarkLabel: "ความเบลอ (โหมดมืด)",
  bgVideoMutedLabel: "ปิดเสียงวิดีโอ",
  bgWarningTitle: "คำเตือนประสิทธิภาพ",
  bgWarningMessage: "อาจส่งผลต่อประสบการณ์การใช้งาน",
  bgWarningContinue: "ดำเนินการต่อ",
  bgCropTitle: "ครอบตัดภาพพื้นหลัง",
  bgCropApply: "ใช้งาน",
  bgCropZoomLabel: "ซูม",
  bgUnsupportedError:
    "รองรับเฉพาะไฟล์รูปภาพยอดนิยม (JPG, PNG, WebP, AVIF, HEIC) และวิดีโอ (MP4, WebM, MOV, MKV) เท่านั้น ไม่รองรับ GIF",
  bgSizeExceededError: "ไฟล์มีขนาดเกินขีดจำกัด 200 MB",
  bgAppliedToast: "อัปเดตพื้นหลังแล้ว",
  bgRemovedToast: "ลบพื้นหลังแล้ว",
  bgTypeImage: "รูปภาพ",
  bgTypeVideo: "วิดีโอ",
  bgTypeNone: "ค่าเริ่มต้น",
};

const V16_DICTIONARIES: Record<Language, V16Dictionary> = {
  en: V16_EN,
  vi: V16_VI,
  zh: V16_ZH,
  ja: V16_JA,
  ru: V16_RU,
  ko: V16_KO,
  th: V16_TH,
};

interface V17Dictionary {
  clearPageCacheBtn: string;
  maxConnPerHostLabel: (n: number) => string;
  a11yReduceMotionTitle: string;
}

const V17_EN: V17Dictionary = {
  clearPageCacheBtn: "Clear chapter pages (keep covers)",
  maxConnPerHostLabel: (n) => `Max connections per host (${n})`,
  a11yReduceMotionTitle: "Reduce motion",
};

const V17_VI: V17Dictionary = {
  clearPageCacheBtn: "Xóa bộ nhớ đệm trang chương (giữ ảnh bìa)",
  maxConnPerHostLabel: (n) => `Kết nối tối đa mỗi máy chủ (${n})`,
  a11yReduceMotionTitle: "Giảm chuyển động",
};

const V17_ZH: V17Dictionary = {
  clearPageCacheBtn: "清除章节页缓存（保留封面）",
  maxConnPerHostLabel: (n) => `单主机最大连接数（${n}）`,
  a11yReduceMotionTitle: "减少动态效果",
};

const V17_JA: V17Dictionary = {
  clearPageCacheBtn: "チャプター画像のみ削除（表紙を保持）",
  maxConnPerHostLabel: (n) => `ホストごとの最大接続数（${n}）`,
  a11yReduceMotionTitle: "モーションを減らす",
};

const V17_RU: V17Dictionary = {
  clearPageCacheBtn: "Очистить страницы глав (сохранить обложки)",
  maxConnPerHostLabel: (n) => `Макс. соединений на хост (${n})`,
  a11yReduceMotionTitle: "Уменьшить анимацию",
};

const V17_KO: V17Dictionary = {
  clearPageCacheBtn: "챕터 페이지 캐시 삭제 (표지 유지)",
  maxConnPerHostLabel: (n) => `호스트당 최대 연결 수 (${n})`,
  a11yReduceMotionTitle: "동작 줄이기",
};

const V17_TH: V17Dictionary = {
  clearPageCacheBtn: "ล้างแคชหน้าตอน (เก็บภาพปกไว้)",
  maxConnPerHostLabel: (n) => `การเชื่อมต่อสูงสุดต่อโฮสต์ (${n})`,
  a11yReduceMotionTitle: "ลดการเคลื่อนไหว",
};

const V17_DICTIONARIES: Record<Language, V17Dictionary> = {
  en: V17_EN,
  vi: V17_VI,
  zh: V17_ZH,
  ja: V17_JA,
  ru: V17_RU,
  ko: V17_KO,
  th: V17_TH,
};

interface V18Dictionary {
  settingsTabAbout: string;
  aboutDeveloperTitle: string;
  aboutInvestorTitle: string;
  aboutGuideTitle: string;
  aboutGuideAdd: string;
  aboutGuideMenu: string;
  aboutGuideTurn: string;
  aboutGuideZoom: string;
  aboutGuideBookmark: string;
  aboutGuideOutro: string;
}

const V18_EN: V18Dictionary = {
  settingsTabAbout: "About",
  aboutDeveloperTitle: "Developer",
  aboutInvestorTitle: "Investor",
  aboutGuideTitle: "How to use",
  aboutGuideAdd: "Paste a manga link into Search, or share it to RtMaga from another app.",
  aboutGuideMenu: "Tap the floating button in the corner to move between screens.",
  aboutGuideTurn: "While reading, tap the left or right edge to turn. Hold to keep scrolling.",
  aboutGuideZoom: "Double-tap or pinch to zoom. Long-press the middle of a page to save it.",
  aboutGuideBookmark: "Bookmark a manga so its new chapters are checked first.",
  aboutGuideOutro: "The rest is yours to discover.",
};

const V18_VI: V18Dictionary = {
  settingsTabAbout: "Giới thiệu",
  aboutDeveloperTitle: "Nhà phát triển",
  aboutInvestorTitle: "Nhà đầu tư",
  aboutGuideTitle: "Hướng dẫn sử dụng",
  aboutGuideAdd: "Dán đường dẫn truyện vào ô Tìm kiếm, hoặc chia sẻ từ ứng dụng khác sang RtMaga.",
  aboutGuideMenu: "Nhấn nút nổi ở góc màn hình để chuyển giữa các trang.",
  aboutGuideTurn: "Khi đọc, chạm mép trái hoặc phải để lật. Giữ tay để cuộn liên tục.",
  aboutGuideZoom: "Chạm đúp hoặc chụm hai ngón để phóng to. Nhấn giữ giữa trang để lưu ảnh.",
  aboutGuideBookmark: "Đánh dấu truyện để được kiểm tra chương mới trước.",
  aboutGuideOutro: "Phần còn lại, mời bạn tự khám phá.",
};

const V18_ZH: V18Dictionary = {
  settingsTabAbout: "关于",
  aboutDeveloperTitle: "开发者",
  aboutInvestorTitle: "投资人",
  aboutGuideTitle: "使用说明",
  aboutGuideAdd: "将漫画链接粘贴到搜索框，或从其他应用分享到 RtMaga。",
  aboutGuideMenu: "点按角落的悬浮按钮即可切换页面。",
  aboutGuideTurn: "阅读时轻触左右边缘翻页，按住可连续滚动。",
  aboutGuideZoom: "双击或双指缩放。长按页面中央可保存图片。",
  aboutGuideBookmark: "收藏漫画，可优先检查其新章节。",
  aboutGuideOutro: "更多功能，等你探索。",
};

const V18_JA: V18Dictionary = {
  settingsTabAbout: "このアプリについて",
  aboutDeveloperTitle: "開発者",
  aboutInvestorTitle: "出資者",
  aboutGuideTitle: "使い方",
  aboutGuideAdd: "漫画のリンクを検索欄に貼り付けるか、他のアプリから RtMaga に共有します。",
  aboutGuideMenu: "画面の隅にあるボタンをタップして、画面を切り替えます。",
  aboutGuideTurn: "読書中は左右の端をタップしてページを送ります。長押しで連続スクロールします。",
  aboutGuideZoom: "ダブルタップかピンチで拡大します。ページ中央を長押しすると画像を保存できます。",
  aboutGuideBookmark: "ブックマークした漫画は、新しい話が優先して確認されます。",
  aboutGuideOutro: "ほかの機能は、ぜひ自分で見つけてください。",
};

const V18_RU: V18Dictionary = {
  settingsTabAbout: "О приложении",
  aboutDeveloperTitle: "Разработчик",
  aboutInvestorTitle: "Инвестор",
  aboutGuideTitle: "Как пользоваться",
  aboutGuideAdd: "Вставьте ссылку на мангу в поиск или поделитесь ею с RtMaga из другого приложения.",
  aboutGuideMenu: "Нажмите плавающую кнопку в углу, чтобы переходить между экранами.",
  aboutGuideTurn: "При чтении касайтесь левого или правого края, чтобы листать. Удерживайте для прокрутки.",
  aboutGuideZoom: "Увеличивайте двойным касанием или щипком. Долгое нажатие в центре сохраняет страницу.",
  aboutGuideBookmark: "Добавьте мангу в закладки, чтобы новые главы проверялись в первую очередь.",
  aboutGuideOutro: "Остальное откройте для себя сами.",
};

const V18_KO: V18Dictionary = {
  settingsTabAbout: "정보",
  aboutDeveloperTitle: "개발자",
  aboutInvestorTitle: "투자자",
  aboutGuideTitle: "사용 방법",
  aboutGuideAdd: "만화 링크를 검색창에 붙여넣거나 다른 앱에서 RtMaga로 공유하세요.",
  aboutGuideMenu: "모서리의 떠 있는 버튼을 눌러 화면을 이동하세요.",
  aboutGuideTurn: "읽는 중에는 왼쪽이나 오른쪽 가장자리를 눌러 넘기세요. 길게 누르면 계속 스크롤됩니다.",
  aboutGuideZoom: "두 번 탭하거나 두 손가락으로 확대하세요. 페이지 가운데를 길게 누르면 이미지를 저장합니다.",
  aboutGuideBookmark: "만화를 북마크하면 새 화를 먼저 확인합니다.",
  aboutGuideOutro: "나머지는 직접 둘러보세요.",
};

const V18_TH: V18Dictionary = {
  settingsTabAbout: "เกี่ยวกับ",
  aboutDeveloperTitle: "ผู้พัฒนา",
  aboutInvestorTitle: "ผู้ลงทุน",
  aboutGuideTitle: "วิธีใช้งาน",
  aboutGuideAdd: "วางลิงก์มังงะในช่องค้นหา หรือแชร์จากแอปอื่นมาที่ RtMaga",
  aboutGuideMenu: "แตะปุ่มลอยที่มุมจอเพื่อสลับหน้า",
  aboutGuideTurn: "ขณะอ่าน แตะขอบซ้ายหรือขวาเพื่อเปลี่ยนหน้า กดค้างเพื่อเลื่อนต่อเนื่อง",
  aboutGuideZoom: "แตะสองครั้งหรือจีบนิ้วเพื่อซูม กดค้างกลางหน้าเพื่อบันทึกรูป",
  aboutGuideBookmark: "บุ๊กมาร์กมังงะเพื่อให้ตรวจตอนใหม่ก่อน",
  aboutGuideOutro: "ที่เหลือลองค้นพบด้วยตัวคุณเอง",
};

const V18_DICTIONARIES: Record<Language, V18Dictionary> = {
  en: V18_EN,
  vi: V18_VI,
  zh: V18_ZH,
  ja: V18_JA,
  ru: V18_RU,
  ko: V18_KO,
  th: V18_TH,
};

interface V19Dictionary {
  copiedToast: string;
  copyLinkBtn: string;
  randomMangaNeedMore: string;
  randomMangaTitleCount: (n: number) => string;
  randomMangaUnreadCount: (n: number) => string;
  flexCardTapHint: string;
  flexCardEditHint: string;
  flexCardHideCover: string;
  flexCardShowCover: string;
  flexCardLightBg: string;
  flexCardDarkBg: string;
  flexCardHide: string;
  flexCardShow: string;
  flexCardHideDesc: string;
  flexCardShowDesc: string;
  flexCardHideStats: string;
  flexCardShowStats: string;
  flexCardHideQr: string;
  flexCardShowQr: string;
  flexCardCoverLeft: string;
  flexCardCoverRight: string;
  flexCardZoom: string;
  flexCardResetLayout: string;
  flexCardDone: string;
  flexCardAuthorLabel: string;
  flexCardChaptersLabel: string;
  flexCardRatingLabel: string;
  flexCardViewsLabel: string;
  flexCardScanToRead: string;
  flexCardReadNow: string;
  flexCardCustomizeBtn: string;
  flexCardSavedToast: string;
  flexCardSaveFailedToast: string;
  flexCardShareFailedToast: string;
  flexCardSpotCover: string;
  flexCardSpotGenre: string;
  flexCardSpotMeta: string;
  flexCardSpotTitle: string;
  flexCardSpotTags: string;
  flexCardSpotDesc: string;
  flexCardSpotStats: string;
  flexCardSpotFooter: string;
  flexCardSpotQr: string;
  flexCardSpotProgress: string;
  flexCardSourcePlaceholder: string;
  flexCardStatusPlaceholder: string;
}

const V19_EN: V19Dictionary = {
  copiedToast: "Copied",
  copyLinkBtn: "Copy link",
  randomMangaNeedMore: "Add more titles to roll",
  randomMangaTitleCount: (n) => (n === 1 ? "1 title" : `${n} titles`),
  randomMangaUnreadCount: (n) => `${n} unread`,
  flexCardTapHint: "Tap any area to edit · Tap cover to move · Hold to tilt",
  flexCardEditHint: "Drag cover or elements to reposition · Tap cover when done",
  flexCardHideCover: "Hide cover",
  flexCardShowCover: "Show cover",
  flexCardLightBg: "Light theme",
  flexCardDarkBg: "Dark theme",
  flexCardHide: "Hide",
  flexCardShow: "Show",
  flexCardHideDesc: "Hide summary",
  flexCardShowDesc: "Show summary",
  flexCardHideStats: "Hide stats",
  flexCardShowStats: "Show stats",
  flexCardHideQr: "Hide QR",
  flexCardShowQr: "Show QR",
  flexCardCoverLeft: "Cover Left",
  flexCardCoverRight: "Cover Right",
  flexCardZoom: "Zoom",
  flexCardResetLayout: "Reset",
  flexCardDone: "Done",
  flexCardAuthorLabel: "Author",
  flexCardChaptersLabel: "Chapters",
  flexCardRatingLabel: "Rating",
  flexCardViewsLabel: "Reads",
  flexCardScanToRead: "Scan to read",
  flexCardReadNow: "Read now →",
  flexCardCustomizeBtn: "Layout & elements",
  flexCardSavedToast: "Saved to Photos",
  flexCardSaveFailedToast: "Could not save image",
  flexCardShareFailedToast: "Could not copy link",
  flexCardSpotCover: "Cover",
  flexCardSpotGenre: "Genre",
  flexCardSpotMeta: "Source & status",
  flexCardSpotTitle: "Title",
  flexCardSpotTags: "Tags",
  flexCardSpotDesc: "Summary",
  flexCardSpotStats: "Stats",
  flexCardSpotFooter: "Link & QR",
  flexCardSpotQr: "QR",
  flexCardSpotProgress: "Progress",
  flexCardSourcePlaceholder: "Source",
  flexCardStatusPlaceholder: "Status",
};

const V19_VI: V19Dictionary = {
  copiedToast: "Đã sao chép",
  copyLinkBtn: "Sao chép liên kết",
  randomMangaNeedMore: "Thêm truyện để quay",
  randomMangaTitleCount: (n) => `${n} truyện`,
  randomMangaUnreadCount: (n) => `${n} chưa đọc`,
  flexCardTapHint: "Chạm từng vùng để sửa · Chạm bìa để dời vị trí · Giữ để nghiêng",
  flexCardEditHint: "Kéo ảnh bìa hoặc mục bất kỳ để dời vị trí · Chạm bìa để xong",
  flexCardHideCover: "Ẩn ảnh bìa",
  flexCardShowCover: "Hiện ảnh bìa",
  flexCardLightBg: "Nền sáng",
  flexCardDarkBg: "Nền tối",
  flexCardHide: "Ẩn",
  flexCardShow: "Hiện",
  flexCardHideDesc: "Ẩn mô tả",
  flexCardShowDesc: "Hiện mô tả",
  flexCardHideStats: "Ẩn thống kê",
  flexCardShowStats: "Hiện thống kê",
  flexCardHideQr: "Ẩn mã QR",
  flexCardShowQr: "Hiện mã QR",
  flexCardCoverLeft: "Bìa trái",
  flexCardCoverRight: "Bìa phải",
  flexCardZoom: "Thu phóng",
  flexCardResetLayout: "Đặt lại",
  flexCardDone: "Xong",
  flexCardAuthorLabel: "Tác giả",
  flexCardChaptersLabel: "Chương",
  flexCardRatingLabel: "Đánh giá",
  flexCardViewsLabel: "Lượt đọc",
  flexCardScanToRead: "Quét để đọc",
  flexCardReadNow: "Đọc ngay →",
  flexCardCustomizeBtn: "Bố cục & hiển thị",
  flexCardSavedToast: "Đã lưu ảnh vào thư viện",
  flexCardSaveFailedToast: "Không thể lưu ảnh",
  flexCardShareFailedToast: "Không thể sao chép liên kết",
  flexCardSpotCover: "Ảnh bìa",
  flexCardSpotGenre: "Thể loại",
  flexCardSpotMeta: "Nguồn & trạng thái",
  flexCardSpotTitle: "Tiêu đề",
  flexCardSpotTags: "Thẻ",
  flexCardSpotDesc: "Mô tả",
  flexCardSpotStats: "Thống kê",
  flexCardSpotFooter: "Liên kết & mã QR",
  flexCardSpotQr: "Mã QR",
  flexCardSpotProgress: "Tiến độ",
  flexCardSourcePlaceholder: "Nguồn",
  flexCardStatusPlaceholder: "Trạng thái",
};

const V19_ZH: V19Dictionary = {
  copiedToast: "已复制",
  copyLinkBtn: "复制链接",
  randomMangaNeedMore: "请先添加更多作品",
  randomMangaTitleCount: (n) => `${n} 部作品`,
  randomMangaUnreadCount: (n) => `${n} 话未读`,
  flexCardTapHint: "轻触区域编辑 · 轻触封面移动位置 · 长按倾斜",
  flexCardEditHint: "拖动封面或元素调整位置 · 轻触封面完成",
  flexCardHideCover: "隐藏封面",
  flexCardShowCover: "显示封面",
  flexCardLightBg: "浅色主题",
  flexCardDarkBg: "深色主题",
  flexCardHide: "隐藏",
  flexCardShow: "显示",
  flexCardHideDesc: "隐藏简介",
  flexCardShowDesc: "显示简介",
  flexCardHideStats: "隐藏统计",
  flexCardShowStats: "显示统计",
  flexCardHideQr: "隐藏二维码",
  flexCardShowQr: "显示二维码",
  flexCardCoverLeft: "封面居左",
  flexCardCoverRight: "封面居右",
  flexCardZoom: "缩放",
  flexCardResetLayout: "重置",
  flexCardDone: "完成",
  flexCardAuthorLabel: "作者",
  flexCardChaptersLabel: "章节",
  flexCardRatingLabel: "评分",
  flexCardViewsLabel: "阅读量",
  flexCardScanToRead: "扫码阅读",
  flexCardReadNow: "立即阅读 →",
  flexCardCustomizeBtn: "布局与元素",
  flexCardSavedToast: "已保存到相册",
  flexCardSaveFailedToast: "无法保存图片",
  flexCardShareFailedToast: "无法复制链接",
  flexCardSpotCover: "封面",
  flexCardSpotGenre: "分类",
  flexCardSpotMeta: "来源与状态",
  flexCardSpotTitle: "标题",
  flexCardSpotTags: "标签",
  flexCardSpotDesc: "简介",
  flexCardSpotStats: "统计",
  flexCardSpotFooter: "链接与二维码",
  flexCardSpotQr: "二维码",
  flexCardSpotProgress: "进度",
  flexCardSourcePlaceholder: "来源",
  flexCardStatusPlaceholder: "状态",
};

const V19_JA: V19Dictionary = {
  copiedToast: "コピーしました",
  copyLinkBtn: "リンクをコピー",
  randomMangaNeedMore: "作品を追加すると回せます",
  randomMangaTitleCount: (n) => `${n} 作品`,
  randomMangaUnreadCount: (n) => `未読 ${n}`,
  flexCardTapHint: "各項目をタップして編集 · 表紙タップで位置調整 · 長押しで傾ける",
  flexCardEditHint: "表紙や項目をドラッグして移動 · 表紙タップで完了",
  flexCardHideCover: "表紙を隠す",
  flexCardShowCover: "表紙を表示",
  flexCardLightBg: "ライトテーマ",
  flexCardDarkBg: "ダークテーマ",
  flexCardHide: "非表示",
  flexCardShow: "表示",
  flexCardHideDesc: "あらすじを隠す",
  flexCardShowDesc: "あらすじを表示",
  flexCardHideStats: "統計を隠す",
  flexCardShowStats: "統計を表示",
  flexCardHideQr: "QRを隠す",
  flexCardShowQr: "QRを表示",
  flexCardCoverLeft: "左に表紙",
  flexCardCoverRight: "右に表紙",
  flexCardZoom: "ズーム",
  flexCardResetLayout: "リセット",
  flexCardDone: "完了",
  flexCardAuthorLabel: "作者",
  flexCardChaptersLabel: "話数",
  flexCardRatingLabel: "評価",
  flexCardViewsLabel: "閲覧数",
  flexCardScanToRead: "スキャンして読む",
  flexCardReadNow: "今すぐ読む →",
  flexCardCustomizeBtn: "レイアウトと要素",
  flexCardSavedToast: "写真に保存しました",
  flexCardSaveFailedToast: "画像を保存できませんでした",
  flexCardShareFailedToast: "リンクをコピーできませんでした",
  flexCardSpotCover: "表紙",
  flexCardSpotGenre: "ジャンル",
  flexCardSpotMeta: "出典と連載状況",
  flexCardSpotTitle: "タイトル",
  flexCardSpotTags: "タグ",
  flexCardSpotDesc: "あらすじ",
  flexCardSpotStats: "統計",
  flexCardSpotFooter: "リンクとQR",
  flexCardSpotQr: "QR",
  flexCardSpotProgress: "進捗",
  flexCardSourcePlaceholder: "出典",
  flexCardStatusPlaceholder: "状況",
};

const V19_RU: V19Dictionary = {
  copiedToast: "Скопировано",
  copyLinkBtn: "Копировать ссылку",
  randomMangaNeedMore: "Добавьте ещё мангу для выбора",
  randomMangaTitleCount: (n) => `${n} тайтлов`,
  randomMangaUnreadCount: (n) => `Непрочитано: ${n}`,
  flexCardTapHint: "Нажмите на область · Нажмите обложку для сдвига · Удерживайте для наклона",
  flexCardEditHint: "Перетащите обложку или элементы · Нажмите обложку, чтобы завершить",
  flexCardHideCover: "Скрыть обложку",
  flexCardShowCover: "Показать обложку",
  flexCardLightBg: "Светлая тема",
  flexCardDarkBg: "Тёмная тема",
  flexCardHide: "Скрыть",
  flexCardShow: "Показать",
  flexCardHideDesc: "Скрыть описание",
  flexCardShowDesc: "Показать описание",
  flexCardHideStats: "Скрыть статистику",
  flexCardShowStats: "Показать статистику",
  flexCardHideQr: "Скрыть QR",
  flexCardShowQr: "Показать QR",
  flexCardCoverLeft: "Обложка слева",
  flexCardCoverRight: "Обложка справа",
  flexCardZoom: "Масштаб",
  flexCardResetLayout: "Сбросить",
  flexCardDone: "Готово",
  flexCardAuthorLabel: "Автор",
  flexCardChaptersLabel: "Главы",
  flexCardRatingLabel: "Рейтинг",
  flexCardViewsLabel: "Чтения",
  flexCardScanToRead: "Сканировать",
  flexCardReadNow: "Читать →",
  flexCardCustomizeBtn: "Макет и элементы",
  flexCardSavedToast: "Сохранено в галерею",
  flexCardSaveFailedToast: "Не удалось сохранить изображение",
  flexCardShareFailedToast: "Не удалось скопировать ссылку",
  flexCardSpotCover: "Обложка",
  flexCardSpotGenre: "Жанр",
  flexCardSpotMeta: "Источник и статус",
  flexCardSpotTitle: "Название",
  flexCardSpotTags: "Теги",
  flexCardSpotDesc: "Описание",
  flexCardSpotStats: "Статистика",
  flexCardSpotFooter: "Ссылка и QR",
  flexCardSpotQr: "QR",
  flexCardSpotProgress: "Прогресс",
  flexCardSourcePlaceholder: "Источник",
  flexCardStatusPlaceholder: "Статус",
};

const V19_KO: V19Dictionary = {
  copiedToast: "복사됨",
  copyLinkBtn: "링크 복사",
  randomMangaNeedMore: "작품을 더 추가해 주세요",
  randomMangaTitleCount: (n) => `${n}개 작품`,
  randomMangaUnreadCount: (n) => `미읽음 ${n}`,
  flexCardTapHint: "영역 탭으로 편집 · 표지 탭으로 이동 · 길게 눌러 기울이기",
  flexCardEditHint: "표지나 항목을 끌어 이동 · 완료하려면 표지를 탭",
  flexCardHideCover: "표지 숨기기",
  flexCardShowCover: "표지 표시",
  flexCardLightBg: "밝은 테마",
  flexCardDarkBg: "어두운 테마",
  flexCardHide: "숨기기",
  flexCardShow: "표시",
  flexCardHideDesc: "설명 숨기기",
  flexCardShowDesc: "설명 표시",
  flexCardHideStats: "통계 숨기기",
  flexCardShowStats: "통계 표시",
  flexCardHideQr: "QR 숨기기",
  flexCardShowQr: "QR 표시",
  flexCardCoverLeft: "표지 왼쪽",
  flexCardCoverRight: "표지 오른쪽",
  flexCardZoom: "확대",
  flexCardResetLayout: "초기화",
  flexCardDone: "완료",
  flexCardAuthorLabel: "작가",
  flexCardChaptersLabel: "화수",
  flexCardRatingLabel: "평점",
  flexCardViewsLabel: "조회수",
  flexCardScanToRead: "스캔하여 읽기",
  flexCardReadNow: "지금 읽기 →",
  flexCardCustomizeBtn: "레이아웃 및 요소",
  flexCardSavedToast: "사진에 저장됨",
  flexCardSaveFailedToast: "이미지를 저장할 수 없습니다",
  flexCardShareFailedToast: "링크를 복사할 수 없습니다",
  flexCardSpotCover: "표지",
  flexCardSpotGenre: "장르",
  flexCardSpotMeta: "출처 및 상태",
  flexCardSpotTitle: "제목",
  flexCardSpotTags: "태그",
  flexCardSpotDesc: "설명",
  flexCardSpotStats: "통계",
  flexCardSpotFooter: "링크 및 QR",
  flexCardSpotQr: "QR",
  flexCardSpotProgress: "진행률",
  flexCardSourcePlaceholder: "출처",
  flexCardStatusPlaceholder: "상태",
};

const V19_TH: V19Dictionary = {
  copiedToast: "คัดลอกแล้ว",
  copyLinkBtn: "คัดลอกลิงก์",
  randomMangaNeedMore: "เพิ่มเรื่องก่อนเพื่อสุ่ม",
  randomMangaTitleCount: (n) => `${n} เรื่อง`,
  randomMangaUnreadCount: (n) => `ยังไม่อ่าน ${n}`,
  flexCardTapHint: "แตะส่วนต่างๆ เพื่อแก้ · แตะปกเพื่อย้ายตำแหน่ง · กดค้างเพื่อเอียง",
  flexCardEditHint: "ลากปกหรือข้อความเพื่อย้ายตำแหน่ง · แตะปกเมื่อเสร็จ",
  flexCardHideCover: "ซ่อนปก",
  flexCardShowCover: "แสดงปก",
  flexCardLightBg: "ธีมสว่าง",
  flexCardDarkBg: "ธีมมืด",
  flexCardHide: "ซ่อน",
  flexCardShow: "แสดง",
  flexCardHideDesc: "ซ่อนเรื่องย่อ",
  flexCardShowDesc: "แสดงเรื่องย่อ",
  flexCardHideStats: "ซ่อนสถิติ",
  flexCardShowStats: "แสดงสถิติ",
  flexCardHideQr: "ซ่อน QR",
  flexCardShowQr: "แสดง QR",
  flexCardCoverLeft: "ปกซ้าย",
  flexCardCoverRight: "ปกขวา",
  flexCardZoom: "ซูม",
  flexCardResetLayout: "รีเซ็ต",
  flexCardDone: "เสร็จ",
  flexCardAuthorLabel: "ผู้แต่ง",
  flexCardChaptersLabel: "ตอน",
  flexCardRatingLabel: "คะแนน",
  flexCardViewsLabel: "ยอดอ่าน",
  flexCardScanToRead: "สแกนเพื่ออ่าน",
  flexCardReadNow: "อ่านเลย →",
  flexCardCustomizeBtn: "จัดวางและองค์ประกอบ",
  flexCardSavedToast: "บันทึกลงคลังภาพแล้ว",
  flexCardSaveFailedToast: "ไม่สามารถบันทึกรูปภาพได้",
  flexCardShareFailedToast: "ไม่สามารถคัดลอกลิงก์ได้",
  flexCardSpotCover: "ปก",
  flexCardSpotGenre: "หมวดหมู่",
  flexCardSpotMeta: "แหล่งที่มาและสถานะ",
  flexCardSpotTitle: "ชื่อเรื่อง",
  flexCardSpotTags: "แท็ก",
  flexCardSpotDesc: "เรื่องย่อ",
  flexCardSpotStats: "สถิติ",
  flexCardSpotFooter: "ลิงก์และ QR",
  flexCardSpotQr: "QR",
  flexCardSpotProgress: "ความคืบหน้า",
  flexCardSourcePlaceholder: "แหล่งที่มา",
  flexCardStatusPlaceholder: "สถานะ",
};

const V19_DICTIONARIES: Record<Language, V19Dictionary> = {
  en: V19_EN,
  vi: V19_VI,
  zh: V19_ZH,
  ja: V19_JA,
  ru: V19_RU,
  ko: V19_KO,
  th: V19_TH,
};

export interface V20Dictionary {
  urlSuggestionsTitle: string;
  urlNonCanvasOnly: string;
  urlCanvasDirectBadge: string;
  urlCanvasProtectedBadge: string;
  urlCanvasUnknownBadge: string;
  urlDiscoveryEmpty: string;
  urlDiscoveryProbing: (done: number, total: number) => string;
  urlDiscoveryChapters: (count: number, estimated: boolean) => string;
  urlDiscoveryInLibrary: string;
  urlDiscoverySectionTitle: string;
  urlDiscoveryDefaultNonCanvas: string;
  urlDiscoveryCustomEndpoint: string;
  urlDiscoveryCustomKey: string;
  aiTranslateTitle: string;
  aiTranslateBtn: string;
  aiTranslateEnable: string;
  aiTranslateEngineLabel: string;
  aiEngineGoogle: string;
  aiEngineLocalNmt: string;
  aiEngineLocalSlm: string;
  aiEngineGemini: string;
  aiEngineGroq: string;
  aiEngineOpenRouter: string;
  aiSourceLangLabel: string;
  aiTargetLangLabel: string;
  aiLangAuto: string;
  aiTargetFollowApp: string;
  aiSwapLangs: string;
  aiDirectionLabel: string;
  aiDirectionAuto: string;
  aiDirectionRtl: string;
  aiDirectionLtr: string;
  aiStyleLabel: string;
  aiStyleNatural: string;
  aiStyleLiteral: string;
  aiStyleCasual: string;
  aiHonorificsLabel: string;
  aiHonorificsKeep: string;
  aiHonorificsAdapt: string;
  aiUseChapterContext: string;
  aiSfxModeLabel: string;
  aiSfxSkip: string;
  aiSfxTranslate: string;
  aiOverlayModeLabel: string;
  aiOverlayReplace: string;
  aiOverlayPeek: string;
  aiOverlayOriginal: string;
  aiFontScaleLabel: (pct: number) => string;
  aiMaskOpacityLabel: (pct: number) => string;
  aiTriggerModeLabel: string;
  aiTriggerManual: string;
  aiTriggerAuto: string;
  aiAutoFallbackLabel: string;
  aiApiKeyLabel: string;
  aiApiKeyPlaceholder: string;
  aiModelPresetLabel: string;
  aiCustomModelLabel: string;
  aiFetchModelsBtn: string;
  aiKeyValidToast: string;
  aiOfflinePacksTitle: string;
  aiOfflinePacksHint: string;
  aiNmtPackFastBadge: string;
  aiNmtPackBalancedBadge: string;
  aiNmtPackAccurateBadge: string;
  aiNmtPackActiveBadge: string;
  aiNmtPackUseBtn: string;
  aiNmtPackCancelBtn: string;
  aiNmtPackVerifying: string;
  aiNmtPackSpecLine: (size: string, ramGb: number, storageGb: number) => string;
  aiNmtPackDeviceSpec: (ram: string, free: string) => string;
  aiNmtPackLowRamWarn: (ramGb: number) => string;
  aiNmtPackLowStorageWarn: (storageGb: number) => string;
  aiOcrPacksTitle: string;
  aiOcrPacksHint: string;
  aiOcrActiveBadge: (engine: string) => string;
  aiDownloadPackBtn: string;
  aiDeletePackBtn: string;
  aiDownloadedBadge: string;
  aiLocalSlmEndpointLabel: string;
  aiLocalSlmSaveBtn: string;
  aiClearCacheBtn: string;
  aiAdvancedOptions: string;
  aiCacheClearedToast: (n: number) => string;
  aiRetranslatePageBtn: string;
  aiSaveTranslatedPageBtn: string;
  aiSavedTranslatedToast: string;
  aiRamExitTitle: string;
  aiRamExitBody: string;
  aiRamExitConfirmBtn: string;
  aiRamExitContinueBtn: string;
  aiGlossaryTitle: string;
  aiGlossarySrcPlaceholder: string;
  aiGlossaryDstPlaceholder: string;
  aiGlossaryReadingPlaceholder: string;
  aiGlossaryAliasesPlaceholder: string;
  aiGlossaryPendingBadge: string;
  aiGlossaryLockLabel: string;
  aiGlossaryMissingWarning: (names: string) => string;
  aiGlossaryTypeCharacter: string;
  aiGlossaryTypePlace: string;
  aiGlossaryTypeStructure: string;
  aiGlossaryTypeOrg: string;
  aiGlossaryTypeOther: string;
  aiGlossaryAddBtn: string;
  aiPeekOriginalBtn: string;
  aiFallbackNotice: string;
  aiNoTextFound: string;
  aiTranslatingPage: string;
  aiMissingApiKeyHint: string;
  aiMissingLocalPackHint: (langs: string) => string;
  aiDownloadNetworkLabel: string;
  aiDownloadWifiOnly: string;
  aiDownloadAnyNetwork: string;
  aiGmsUnavailableHint: string;
  aiApplyKeyAndTranslateBtn: string;
  aiInvalidApiKeyErr: string;
  aiProviderForbiddenErr: string;
  aiInsufficientCreditsErr: string;
  aiModelNotFoundErr: string;
  aiRateLimitedErr: string;
  aiNetworkErr: string;
}

const V20_EN: V20Dictionary = {
  urlSuggestionsTitle: "URL Suggestions",
  urlNonCanvasOnly: "Non-Canvas Only",
  urlCanvasDirectBadge: "Direct",
  urlCanvasProtectedBadge: "Canvas",
  urlCanvasUnknownBadge: "Unknown",
  urlDiscoveryEmpty: "No matching URLs found",
  urlDiscoveryProbing: (done, total) => `Checking URLs (${done}/${total})...`,
  urlDiscoveryChapters: (count, estimated) => `${estimated ? "~" : ""}${count} ch`,
  urlDiscoveryInLibrary: "In library",
  urlDiscoverySectionTitle: "URL Auto-Discovery",
  urlDiscoveryDefaultNonCanvas: "Default to Non-Canvas filter",
  urlDiscoveryCustomEndpoint: "Custom Search Endpoint",
  urlDiscoveryCustomKey: "Custom Search API Key",
  aiTranslateTitle: "AI Image Translation",
  aiTranslateBtn: "Translate",
  aiTranslateEnable: "Translate chapter",
  aiTranslateEngineLabel: "Translation Engine",
  aiEngineGoogle: "Google Translate (Default)",
  aiEngineLocalNmt: "Local AI (Qwen3.5 Offline)",
  aiEngineLocalSlm: "Local SLM (127.0.0.1)",
  aiEngineGemini: "Google AI Studio (Gemini)",
  aiEngineGroq: "Groq (Ultra-Fast)",
  aiEngineOpenRouter: "OpenRouter",
  aiSourceLangLabel: "Source language",
  aiTargetLangLabel: "Target language",
  aiLangAuto: "Auto detect",
  aiTargetFollowApp: "Follow app language",
  aiSwapLangs: "Swap languages",
  aiDirectionLabel: "Reading direction",
  aiDirectionAuto: "Auto",
  aiDirectionRtl: "Manga (RTL)",
  aiDirectionLtr: "Comic / Manhwa (LTR)",
  aiStyleLabel: "Translation style",
  aiStyleNatural: "Natural",
  aiStyleLiteral: "Literal",
  aiStyleCasual: "Casual",
  aiHonorificsLabel: "Honorifics (-san, -kun)",
  aiHonorificsKeep: "Keep",
  aiHonorificsAdapt: "Adapt",
  aiUseChapterContext: "Chapter continuity context",
  aiSfxModeLabel: "Sound effects (SFX)",
  aiSfxSkip: "Skip SFX",
  aiSfxTranslate: "Translate SFX",
  aiOverlayModeLabel: "Overlay display",
  aiOverlayReplace: "Replace bubbles",
  aiOverlayPeek: "Tap bubble to peek original",
  aiOverlayOriginal: "Original only",
  aiFontScaleLabel: (pct) => `Font scale (${pct}%)`,
  aiMaskOpacityLabel: (pct) => `Bubble mask opacity (${pct}%)`,
  aiTriggerModeLabel: "Trigger mode",
  aiTriggerManual: "Manual per page",
  aiTriggerAuto: "Auto-translate chapter",
  aiAutoFallbackLabel: "Switch to Google Translate on error",
  aiApiKeyLabel: "API Key",
  aiApiKeyPlaceholder: "Paste API key",
  aiModelPresetLabel: "Model",
  aiCustomModelLabel: "Custom Model ID",
  aiFetchModelsBtn: "Fetch Models / Test Key",
  aiKeyValidToast: "API key verified",
  aiOfflinePacksTitle: "Offline AI Models (Qwen3.5)",
  aiOfflinePacksHint:
    "Zero models bundled in APK. 1-click download covers all 12 app languages offline.",
  aiNmtPackFastBadge: "Fastest",
  aiNmtPackBalancedBadge: "Balanced",
  aiNmtPackAccurateBadge: "High Accuracy",
  aiNmtPackActiveBadge: "Active",
  aiNmtPackUseBtn: "Use",
  aiNmtPackCancelBtn: "Cancel",
  aiNmtPackVerifying: "Verifying SHA-256...",
  aiNmtPackSpecLine: (size, ramGb, storageGb) =>
    `${size} · Rec: RAM ${ramGb} GB+, Free ${storageGb} GB+`,
  aiNmtPackDeviceSpec: (ram, free) => `This device: RAM ${ram} · Free ${free}`,
  aiNmtPackLowRamWarn: (ramGb) => `Recommended RAM is ${ramGb} GB+ (may run slowly or OOM).`,
  aiNmtPackLowStorageWarn: (storageGb) => `Needs at least ${storageGb} GB free storage.`,
  aiOcrPacksTitle: "Enhanced Small-Text OCR (PP-OCRv6)",
  aiOcrPacksHint: "Optional ONNX packs downloaded on demand for tiny 9-12px manga text, vertical Japanese, Russian, and Thai.",
  aiOcrActiveBadge: (engine) => (engine === "ppocr_v6" ? "Active: PP-OCRv6" : "Active: ML Kit"),
  aiDownloadPackBtn: "Download",
  aiDeletePackBtn: "Delete",
  aiDownloadedBadge: "Ready",
  aiLocalSlmEndpointLabel: "Local SLM Endpoint",
  aiLocalSlmSaveBtn: "Save Endpoint",
  aiClearCacheBtn: "Clear translation cache",
  aiAdvancedOptions: "Advanced options",
  aiCacheClearedToast: (n) => `Cleared ${n} cached entries`,
  aiRetranslatePageBtn: "Re-translate page",
  aiSaveTranslatedPageBtn: "Save translated page",
  aiSavedTranslatedToast: "Saved translated page to gallery",
  aiRamExitTitle: "Free RAM before next chapter",
  aiRamExitBody:
    "AI translation is active. Switching chapters directly can build up memory and risk out-of-memory crashes. Exit this chapter first to free RAM before opening the next one.",
  aiRamExitConfirmBtn: "Exit chapter (Recommended)",
  aiRamExitContinueBtn: "Decline & continue",
  aiGlossaryTitle: "Manga Glossary",
  aiGlossarySrcPlaceholder: "Original term",
  aiGlossaryDstPlaceholder: "Translated term",
  aiGlossaryReadingPlaceholder: "Reading (kana, optional)",
  aiGlossaryAliasesPlaceholder: "Aliases (comma-separated)",
  aiGlossaryPendingBadge: "Pending",
  aiGlossaryLockLabel: "Lock term",
  aiGlossaryMissingWarning: (names) => `Missing glossary terms in translation: ${names}`,
  aiGlossaryTypeCharacter: "Character",
  aiGlossaryTypePlace: "Place",
  aiGlossaryTypeStructure: "Structure",
  aiGlossaryTypeOrg: "Organization",
  aiGlossaryTypeOther: "Other",
  aiGlossaryAddBtn: "Add",
  aiPeekOriginalBtn: "Peek original",
  aiFallbackNotice: "Using Google Translate backup",
  aiNoTextFound: "No dialogue detected",
  aiTranslatingPage: "Translating...",
  aiMissingApiKeyHint: "Paste an API key to use this cloud engine (no requests sent yet).",
  aiMissingLocalPackHint: (pack) => `Download local AI pack first: ${pack}`,
  aiDownloadNetworkLabel: "Model download network",
  aiDownloadWifiOnly: "Wi-Fi only",
  aiDownloadAnyNetwork: "Any network (Wi-Fi / 4G / VPN)",
  aiGmsUnavailableHint: "Google Play Services unavailable; offline ML Kit packs cannot download.",
  aiApplyKeyAndTranslateBtn: "Save & translate",
  aiInvalidApiKeyErr: "API key was rejected by the provider.",
  aiProviderForbiddenErr: "Provider denied access to this model or request (403).",
  aiInsufficientCreditsErr: "Insufficient API credits or quota (402).",
  aiModelNotFoundErr: "Selected model is unavailable on this provider (404).",
  aiRateLimitedErr: "Rate limit reached. Please retry shortly (429).",
  aiNetworkErr: "Network error while sending translation request.",
};

const V20_VI: V20Dictionary = {
  urlSuggestionsTitle: "Gợi ý URL truyện",
  urlNonCanvasOnly: "Chỉ ảnh trực tiếp",
  urlCanvasDirectBadge: "Ảnh trực tiếp",
  urlCanvasProtectedBadge: "Ảnh bảo vệ",
  urlCanvasUnknownBadge: "Chưa rõ",
  urlDiscoveryEmpty: "Không tìm thấy URL phù hợp",
  urlDiscoveryProbing: (done, total) => `Đang kiểm tra URL (${done}/${total})...`,
  urlDiscoveryChapters: (count, estimated) => `${estimated ? "~" : ""}${count} chương`,
  urlDiscoveryInLibrary: "Trong thư viện",
  urlDiscoverySectionTitle: "Tự động tìm URL",
  urlDiscoveryDefaultNonCanvas: "Mặc định chỉ hiện nguồn ảnh trực tiếp",
  urlDiscoveryCustomEndpoint: "Endpoint tìm kiếm riêng",
  urlDiscoveryCustomKey: "API Key tìm kiếm riêng",
  aiTranslateTitle: "Dịch ảnh truyện AI",
  aiTranslateBtn: "Dịch ảnh",
  aiTranslateEnable: "Bật dịch chương này",
  aiTranslateEngineLabel: "Bộ dịch",
  aiEngineGoogle: "Google Dịch (Mặc định)",
  aiEngineLocalNmt: "AI cục bộ Qwen3.5 (Ngoại tuyến)",
  aiEngineLocalSlm: "SLM cục bộ (127.0.0.1)",
  aiEngineGemini: "Google AI Studio (Gemini)",
  aiEngineGroq: "Groq (Siêu nhanh)",
  aiEngineOpenRouter: "OpenRouter",
  aiSourceLangLabel: "Ngôn ngữ nguồn",
  aiTargetLangLabel: "Ngôn ngữ đích",
  aiLangAuto: "Tự nhận diện",
  aiTargetFollowApp: "Theo ngôn ngữ ứng dụng",
  aiSwapLangs: "Đổi chiều ngôn ngữ",
  aiDirectionLabel: "Hướng đọc khung thoại",
  aiDirectionAuto: "Tự động",
  aiDirectionRtl: "Manga (Phải → Trái)",
  aiDirectionLtr: "Manhwa / Comic (Trái → Phải)",
  aiStyleLabel: "Phong cách dịch",
  aiStyleNatural: "Tự nhiên",
  aiStyleLiteral: "Sát nghĩa",
  aiStyleCasual: "Đời thường",
  aiHonorificsLabel: "Kính ngữ (-san, -kun)",
  aiHonorificsKeep: "Giữ nguyên",
  aiHonorificsAdapt: "Chuyển ngữ",
  aiUseChapterContext: "Nhớ ngữ cảnh trang trước",
  aiSfxModeLabel: "Hiệu ứng âm thanh (SFX)",
  aiSfxSkip: "Bỏ qua SFX",
  aiSfxTranslate: "Dịch SFX",
  aiOverlayModeLabel: "Hiển thị lớp dịch",
  aiOverlayReplace: "Thay chữ trong khung",
  aiOverlayPeek: "Chạm khung để xem gốc",
  aiOverlayOriginal: "Chỉ ảnh gốc",
  aiFontScaleLabel: (pct) => `Cỡ chữ dịch (${pct}%)`,
  aiMaskOpacityLabel: (pct) => `Độ che nền khung (${pct}%)`,
  aiTriggerModeLabel: "Chế độ kích hoạt",
  aiTriggerManual: "Thủ công từng trang",
  aiTriggerAuto: "Tự dịch cả chương",
  aiAutoFallbackLabel: "Tự lùi về Google Dịch khi lỗi",
  aiApiKeyLabel: "API Key",
  aiApiKeyPlaceholder: "Dán API key vào đây",
  aiModelPresetLabel: "Model",
  aiCustomModelLabel: "Model ID tùy chỉnh",
  aiFetchModelsBtn: "Tải danh sách Model / Thử Key",
  aiKeyValidToast: "API key hợp lệ",
  aiOfflinePacksTitle: "Gói AI dịch ngoại tuyến (Qwen3.5)",
  aiOfflinePacksHint:
    "Không nạp sẵn trong APK. Tải 1 chạm dùng chung cho cả 12 ngôn ngữ trong ứng dụng.",
  aiNmtPackFastBadge: "Nhanh nhất",
  aiNmtPackBalancedBadge: "Cân bằng",
  aiNmtPackAccurateBadge: "Chính xác cao",
  aiNmtPackActiveBadge: "Đang dùng",
  aiNmtPackUseBtn: "Chọn",
  aiNmtPackCancelBtn: "Hủy",
  aiNmtPackVerifying: "Đang kiểm tra SHA-256...",
  aiNmtPackSpecLine: (size, ramGb, storageGb) =>
    `${size} · Đề xuất: RAM ${ramGb} GB+, Trống ${storageGb} GB+`,
  aiNmtPackDeviceSpec: (ram, free) => `Máy này: RAM ${ram} · Trống ${free}`,
  aiNmtPackLowRamWarn: (ramGb) => `Đề xuất RAM từ ${ramGb} GB trở lên (có thể chậm hoặc thiếu RAM).`,
  aiNmtPackLowStorageWarn: (storageGb) => `Cần tối thiểu ${storageGb} GB bộ nhớ trống.`,
  aiOcrPacksTitle: "OCR chữ nhỏ tăng cường (PP-OCRv6)",
  aiOcrPacksHint: "Tải gói ONNX theo nhu cầu để nhận diện chuẩn chữ nhỏ 9-12px, tiếng Nhật dọc, tiếng Nga và tiếng Thái.",
  aiOcrActiveBadge: (engine) => (engine === "ppocr_v6" ? "Đang dùng: PP-OCRv6" : "Đang dùng: ML Kit"),
  aiDownloadPackBtn: "Tải về",
  aiDeletePackBtn: "Xóa",
  aiDownloadedBadge: "Sẵn sàng",
  aiLocalSlmEndpointLabel: "Địa chỉ SLM cục bộ",
  aiLocalSlmSaveBtn: "Lưu địa chỉ",
  aiClearCacheBtn: "Xóa bộ nhớ đệm dịch",
  aiAdvancedOptions: "Tùy chọn nâng cao",
  aiCacheClearedToast: (n) => `Đã xóa ${n} mục bộ nhớ đệm dịch`,
  aiRetranslatePageBtn: "Dịch lại trang này",
  aiSaveTranslatedPageBtn: "Lưu ảnh đã dịch",
  aiSavedTranslatedToast: "Đã lưu ảnh đã dịch vào thư viện",
  aiRamExitTitle: "Giải phóng RAM trước khi sang chương mới",
  aiRamExitBody:
    "Dịch AI đang bật. Chuyển chương liên tục dễ tích tụ bộ nhớ và gây tràn RAM. Khuyên bạn thoát chương này trước để giải phóng RAM rồi hãy mở chương mới.",
  aiRamExitConfirmBtn: "Thoát chương này (Khuyên dùng)",
  aiRamExitContinueBtn: "Từ chối & tiếp tục",
  aiGlossaryTitle: "Từ điển riêng cho truyện",
  aiGlossarySrcPlaceholder: "Từ gốc",
  aiGlossaryDstPlaceholder: "Nghĩa dịch",
  aiGlossaryReadingPlaceholder: "Cách đọc kana (tùy chọn)",
  aiGlossaryAliasesPlaceholder: "Biệt danh (cách bằng dấu phẩy)",
  aiGlossaryPendingBadge: "Chờ điền",
  aiGlossaryLockLabel: "Khóa mục",
  aiGlossaryMissingWarning: (names) => `Bản dịch còn thiếu tên riêng: ${names}`,
  aiGlossaryTypeCharacter: "Nhân vật",
  aiGlossaryTypePlace: "Địa danh",
  aiGlossaryTypeStructure: "Công trình",
  aiGlossaryTypeOrg: "Tổ chức",
  aiGlossaryTypeOther: "Khác",
  aiGlossaryAddBtn: "Thêm",
  aiPeekOriginalBtn: "Xem ảnh gốc",
  aiFallbackNotice: "Đã lùi về Google Dịch",
  aiNoTextFound: "Không tìm thấy lời thoại",
  aiTranslatingPage: "Đang dịch...",
  aiMissingApiKeyHint: "Hãy nhập API key để dùng bộ dịch này (chưa gửi yêu cầu nào).",
  aiMissingLocalPackHint: (pack) => `Cần tải gói AI cục bộ trước: ${pack}`,
  aiDownloadNetworkLabel: "Mạng tải gói dịch",
  aiDownloadWifiOnly: "Chỉ Wi-Fi",
  aiDownloadAnyNetwork: "Mọi mạng (Wi-Fi / 4G / VPN)",
  aiGmsUnavailableHint: "Thiếu Google Play Services; không thể tải gói dịch cục bộ.",
  aiApplyKeyAndTranslateBtn: "Lưu & dịch ngay",
  aiInvalidApiKeyErr: "API key không hợp lệ hoặc bị nhà cung cấp từ chối.",
  aiProviderForbiddenErr: "Nhà cung cấp từ chối model hoặc yêu cầu này (403).",
  aiInsufficientCreditsErr: "Tài khoản API hết credit hoặc hạn mức (402).",
  aiModelNotFoundErr: "Model đã chọn không còn khả dụng trên nhà cung cấp (404).",
  aiRateLimitedErr: "Vượt giới hạn tốc độ, thử lại sau ít giây (429).",
  aiNetworkErr: "Lỗi mạng khi gửi yêu cầu dịch.",
};

const V20_ZH: V20Dictionary = {
  urlSuggestionsTitle: "推荐网址",
  urlNonCanvasOnly: "仅非画布",
  urlCanvasDirectBadge: "直链图片",
  urlCanvasProtectedBadge: "Canvas",
  urlCanvasUnknownBadge: "未知",
  urlDiscoveryEmpty: "未找到匹配的网址",
  urlDiscoveryProbing: (done, total) => `正在检测网址 (${done}/${total})...`,
  urlDiscoveryChapters: (count, estimated) => `${estimated ? "~" : ""}${count} 话`,
  urlDiscoveryInLibrary: "已在书架",
  urlDiscoverySectionTitle: "自动发现网址",
  urlDiscoveryDefaultNonCanvas: "默认过滤 Canvas 站点",
  urlDiscoveryCustomEndpoint: "自定义搜索接口",
  urlDiscoveryCustomKey: "自定义搜索 API Key",
  aiTranslateTitle: "AI 漫画图片翻译",
  aiTranslateBtn: "翻译",
  aiTranslateEnable: "翻译本章",
  aiTranslateEngineLabel: "翻译引擎",
  aiEngineGoogle: "Google 翻译（默认）",
  aiEngineLocalNmt: "本地离线 AI（Qwen3.5）",
  aiEngineLocalSlm: "本地 SLM (127.0.0.1)",
  aiEngineGemini: "Google AI Studio (Gemini)",
  aiEngineGroq: "Groq（极速）",
  aiEngineOpenRouter: "OpenRouter",
  aiSourceLangLabel: "源语言",
  aiTargetLangLabel: "目标语言",
  aiLangAuto: "自动检测",
  aiTargetFollowApp: "跟随应用语言",
  aiSwapLangs: "交换语言",
  aiDirectionLabel: "阅读顺序",
  aiDirectionAuto: "自动",
  aiDirectionRtl: "日漫 (右→左)",
  aiDirectionLtr: "条漫 / 美漫 (左→右)",
  aiStyleLabel: "翻译风格",
  aiStyleNatural: "自然",
  aiStyleLiteral: "直译",
  aiStyleCasual: "口语",
  aiHonorificsLabel: "敬语称呼",
  aiHonorificsKeep: "保留",
  aiHonorificsAdapt: "意译",
  aiUseChapterContext: "章节上下文记忆",
  aiSfxModeLabel: "拟声词 (SFX)",
  aiSfxSkip: "跳过 SFX",
  aiSfxTranslate: "翻译 SFX",
  aiOverlayModeLabel: "覆盖显示",
  aiOverlayReplace: "替换气泡文字",
  aiOverlayPeek: "点击气泡看原文",
  aiOverlayOriginal: "仅显示原图",
  aiFontScaleLabel: (pct) => `字体缩放 (${pct}%)`,
  aiMaskOpacityLabel: (pct) => `遮罩不透明度 (${pct}%)`,
  aiTriggerModeLabel: "触发方式",
  aiTriggerManual: "按页手动",
  aiTriggerAuto: "整章自动翻译",
  aiAutoFallbackLabel: "失败时回退 Google 翻译",
  aiApiKeyLabel: "API Key",
  aiApiKeyPlaceholder: "粘贴 API Key",
  aiModelPresetLabel: "模型",
  aiCustomModelLabel: "自定义模型 ID",
  aiFetchModelsBtn: "获取模型 / 测试 Key",
  aiKeyValidToast: "API Key 有效",
  aiOfflinePacksTitle: "离线 AI 翻译模型（Qwen3.5）",
  aiOfflinePacksHint: "APK 不内置模型，一键按需下载，支持应用内全部 12 种语言。",
  aiNmtPackFastBadge: "极速",
  aiNmtPackBalancedBadge: "均衡推荐",
  aiNmtPackAccurateBadge: "高精度",
  aiNmtPackActiveBadge: "使用中",
  aiNmtPackUseBtn: "选用",
  aiNmtPackCancelBtn: "取消",
  aiNmtPackVerifying: "正在校验 SHA-256...",
  aiNmtPackSpecLine: (size, ramGb, storageGb) =>
    `${size} · 建议：内存 ${ramGb} GB+，可用空间 ${storageGb} GB+`,
  aiNmtPackDeviceSpec: (ram, free) => `当前设备：内存 ${ram} · 可用空间 ${free}`,
  aiNmtPackLowRamWarn: (ramGb) => `建议 ${ramGb} GB 及以上内存（可能卡顿或内存不足）。`,
  aiNmtPackLowStorageWarn: (storageGb) => `至少需要 ${storageGb} GB 可用存储空间。`,
  aiOcrPacksTitle: "小字增强 OCR（PP-OCRv6）",
  aiOcrPacksHint: "按需下载 ONNX 模型，精准识别 9-12px 小字、竖排日文、俄语和泰语。",
  aiOcrActiveBadge: (engine) => (engine === "ppocr_v6" ? "当前: PP-OCRv6" : "当前: ML Kit"),
  aiDownloadPackBtn: "下载",
  aiDeletePackBtn: "删除",
  aiDownloadedBadge: "已就绪",
  aiLocalSlmEndpointLabel: "本地 SLM 地址",
  aiLocalSlmSaveBtn: "保存地址",
  aiClearCacheBtn: "清除翻译缓存",
  aiAdvancedOptions: "高级选项",
  aiCacheClearedToast: (n) => `已清除 ${n} 条翻译缓存`,
  aiRetranslatePageBtn: "重新翻译此页",
  aiSaveTranslatedPageBtn: "保存译图",
  aiSavedTranslatedToast: "已保存译图到相册",
  aiRamExitTitle: "切换下一话前释放内存",
  aiRamExitBody:
    "AI 翻译已开启。直接连续切换章节容易累积内存并导致溢出闪退。建议先退出当前章节释放内存，再打开下一话。",
  aiRamExitConfirmBtn: "退出当前章节（推荐）",
  aiRamExitContinueBtn: "忽略并继续",
  aiGlossaryTitle: "作品术语表",
  aiGlossarySrcPlaceholder: "原文词条",
  aiGlossaryDstPlaceholder: "译文词条",
  aiGlossaryReadingPlaceholder: "假名读音（可选）",
  aiGlossaryAliasesPlaceholder: "别名（逗号分隔）",
  aiGlossaryPendingBadge: "待填写",
  aiGlossaryLockLabel: "锁定词条",
  aiGlossaryMissingWarning: (names) => `译文缺少术语: ${names}`,
  aiGlossaryTypeCharacter: "角色",
  aiGlossaryTypePlace: "地名",
  aiGlossaryTypeStructure: "建筑",
  aiGlossaryTypeOrg: "组织",
  aiGlossaryTypeOther: "其他",
  aiGlossaryAddBtn: "添加",
  aiPeekOriginalBtn: "查看原图",
  aiFallbackNotice: "已回退：Google 翻译",
  aiNoTextFound: "未检测到对白",
  aiTranslatingPage: "翻译中...",
  aiMissingApiKeyHint: "请先填写 API Key（未发送任何请求）。",
  aiMissingLocalPackHint: (pack) => `请先下载本地 AI 模型：${pack}`,
  aiDownloadNetworkLabel: "模型下载网络",
  aiDownloadWifiOnly: "仅 Wi-Fi",
  aiDownloadAnyNetwork: "任意网络 (Wi-Fi / 流量 / VPN)",
  aiGmsUnavailableHint: "缺少 Google Play 服务，无法下载离线模型。",
  aiApplyKeyAndTranslateBtn: "保存并翻译",
  aiInvalidApiKeyErr: "API Key 无效或被服务商拒绝。",
  aiProviderForbiddenErr: "服务商拒绝访问该模型或请求 (403)。",
  aiInsufficientCreditsErr: "API 余额或配额不足 (402)。",
  aiModelNotFoundErr: "所选模型在该服务商不可用 (404)。",
  aiRateLimitedErr: "请求过于频繁，请稍后重试 (429)。",
  aiNetworkErr: "发送翻译请求时发生网络错误。",
};

const V20_JA: V20Dictionary = {
  urlSuggestionsTitle: "URL候補",
  urlNonCanvasOnly: "非Canvasのみ",
  urlCanvasDirectBadge: "通常画像",
  urlCanvasProtectedBadge: "Canvas",
  urlCanvasUnknownBadge: "不明",
  urlDiscoveryEmpty: "一致するURLが見つかりません",
  urlDiscoveryProbing: (done, total) => `URL確認中 (${done}/${total})...`,
  urlDiscoveryChapters: (count, estimated) => `${estimated ? "~" : ""}${count} 話`,
  urlDiscoveryInLibrary: "ライブラリ済",
  urlDiscoverySectionTitle: "URL自動検索",
  urlDiscoveryDefaultNonCanvas: "非Canvas優先フィルターを標準化",
  urlDiscoveryCustomEndpoint: "カスタム検索エンドポイント",
  urlDiscoveryCustomKey: "カスタム検索 APIキー",
  aiTranslateTitle: "AI画像翻訳",
  aiTranslateBtn: "翻訳",
  aiTranslateEnable: "この話を翻訳",
  aiTranslateEngineLabel: "翻訳エンジン",
  aiEngineGoogle: "Google翻訳（標準）",
  aiEngineLocalNmt: "ローカルAI（Qwen3.5 オフライン）",
  aiEngineLocalSlm: "ローカルSLM (127.0.0.1)",
  aiEngineGemini: "Google AI Studio (Gemini)",
  aiEngineGroq: "Groq（高速）",
  aiEngineOpenRouter: "OpenRouter",
  aiSourceLangLabel: "原文言語",
  aiTargetLangLabel: "翻訳先言語",
  aiLangAuto: "自動検出",
  aiTargetFollowApp: "アプリ言語に合わせる",
  aiSwapLangs: "言語を入替",
  aiDirectionLabel: "読み方向",
  aiDirectionAuto: "自動",
  aiDirectionRtl: "マンガ (右→左)",
  aiDirectionLtr: "コミック (左→右)",
  aiStyleLabel: "翻訳スタイル",
  aiStyleNatural: "自然",
  aiStyleLiteral: "直訳",
  aiStyleCasual: "カジュアル",
  aiHonorificsLabel: "敬称（さん・くん等）",
  aiHonorificsKeep: "保持",
  aiHonorificsAdapt: "意訳",
  aiUseChapterContext: "前ページの文脈を保持",
  aiSfxModeLabel: "擬音 (SFX)",
  aiSfxSkip: "スキップ",
  aiSfxTranslate: "翻訳する",
  aiOverlayModeLabel: "表示モード",
  aiOverlayReplace: "吹き出し置換",
  aiOverlayPeek: "タップで原文表示",
  aiOverlayOriginal: "原文のみ",
  aiFontScaleLabel: (pct) => `文字サイズ (${pct}%)`,
  aiMaskOpacityLabel: (pct) => `マスク不透明度 (${pct}%)`,
  aiTriggerModeLabel: "起動モード",
  aiTriggerManual: "ページ手動",
  aiTriggerAuto: "話ごと自動翻訳",
  aiAutoFallbackLabel: "失敗時にGoogle翻訳へ切替",
  aiApiKeyLabel: "APIキー",
  aiApiKeyPlaceholder: "APIキーを貼り付け",
  aiModelPresetLabel: "モデル",
  aiCustomModelLabel: "カスタムモデルID",
  aiFetchModelsBtn: "モデル取得 / キー確認",
  aiKeyValidToast: "APIキーを確認しました",
  aiOfflinePacksTitle: "オフラインAI翻訳パック（Qwen3.5）",
  aiOfflinePacksHint: "APKにモデルは含まれません。1タップでDLし全12言語に対応します。",
  aiNmtPackFastBadge: "最速",
  aiNmtPackBalancedBadge: "バランス",
  aiNmtPackAccurateBadge: "高精度",
  aiNmtPackActiveBadge: "使用中",
  aiNmtPackUseBtn: "選択",
  aiNmtPackCancelBtn: "中止",
  aiNmtPackVerifying: "SHA-256 を検証中...",
  aiNmtPackSpecLine: (size, ramGb, storageGb) =>
    `${size} ・推奨: RAM ${ramGb} GB以上 / 空き ${storageGb} GB以上`,
  aiNmtPackDeviceSpec: (ram, free) => `この端末: RAM ${ram} ・空き ${free}`,
  aiNmtPackLowRamWarn: (ramGb) => `推奨RAMは ${ramGb} GB以上です（動作が不安定になる場合があります）。`,
  aiNmtPackLowStorageWarn: (storageGb) => `空き容量が ${storageGb} GB以上必要です。`,
  aiOcrPacksTitle: "高精度・小文字OCR (PP-OCRv6)",
  aiOcrPacksHint: "小さな文字や縦書き日本語・ロシア語・タイ語対応のONNXモデルを任意取得。",
  aiOcrActiveBadge: (engine) => (engine === "ppocr_v6" ? "使用中: PP-OCRv6" : "使用中: ML Kit"),
  aiDownloadPackBtn: "DL",
  aiDeletePackBtn: "削除",
  aiDownloadedBadge: "利用可",
  aiLocalSlmEndpointLabel: "ローカルSLM URL",
  aiLocalSlmSaveBtn: "保存",
  aiClearCacheBtn: "翻訳キャッシュを削除",
  aiAdvancedOptions: "詳細設定",
  aiCacheClearedToast: (n) => `${n} 件のキャッシュを削除しました`,
  aiRetranslatePageBtn: "このページを再翻訳",
  aiSaveTranslatedPageBtn: "翻訳画像を保存",
  aiSavedTranslatedToast: "翻訳画像をギャラリーに保存しました",
  aiRamExitTitle: "次の話へ進む前にRAMを解放",
  aiRamExitBody:
    "AI翻訳が有効です。そのまま次の話へ移動するとメモリが蓄積しRAM不足になる恐れがあります。一度この話を閉じてメモリを解放してから次の話を開くことをおすすめします。",
  aiRamExitConfirmBtn: "この話を閉じる（推奨）",
  aiRamExitContinueBtn: "このまま続ける",
  aiGlossaryTitle: "作品用語集",
  aiGlossarySrcPlaceholder: "原文",
  aiGlossaryDstPlaceholder: "訳語",
  aiGlossaryReadingPlaceholder: "読み（かな・任意）",
  aiGlossaryAliasesPlaceholder: "別名（カンマ区切り）",
  aiGlossaryPendingBadge: "未入力",
  aiGlossaryLockLabel: "ロック",
  aiGlossaryMissingWarning: (names) => `訳文に未反映の用語: ${names}`,
  aiGlossaryTypeCharacter: "人物",
  aiGlossaryTypePlace: "地名",
  aiGlossaryTypeStructure: "施設",
  aiGlossaryTypeOrg: "組織",
  aiGlossaryTypeOther: "その他",
  aiGlossaryAddBtn: "追加",
  aiPeekOriginalBtn: "原文を見る",
  aiFallbackNotice: "フォールバック: Google翻訳",
  aiNoTextFound: "セリフが見つかりません",
  aiTranslatingPage: "翻訳中...",
  aiMissingApiKeyHint: "APIキーを入力してください（リクエストは未送信です）。",
  aiMissingLocalPackHint: (pack) => `先にローカルAIモデルをダウンロードしてください: ${pack}`,
  aiDownloadNetworkLabel: "モデルDLネットワーク",
  aiDownloadWifiOnly: "Wi-Fiのみ",
  aiDownloadAnyNetwork: "すべてのネットワーク",
  aiGmsUnavailableHint: "Google Play開発者サービスが利用できないためオフラインDL不可。",
  aiApplyKeyAndTranslateBtn: "保存して翻訳",
  aiInvalidApiKeyErr: "APIキーが無効または拒否されました。",
  aiProviderForbiddenErr: "プロバイダがモデルまたはリクエストを拒否しました (403)。",
  aiInsufficientCreditsErr: "APIクレジットまたはクォータが不足しています (402)。",
  aiModelNotFoundErr: "選択したモデルはこのプロバイダで利用できません (404)。",
  aiRateLimitedErr: "レート制限に達しました。しばらくしてから再試行してください (429)。",
  aiNetworkErr: "翻訳リクエストの送信中にネットワークエラーが発生しました。",
};

const V20_RU: V20Dictionary = {
  urlSuggestionsTitle: "Подходящие URL",
  urlNonCanvasOnly: "Только без Canvas",
  urlCanvasDirectBadge: "Прямые",
  urlCanvasProtectedBadge: "Canvas",
  urlCanvasUnknownBadge: "Неизвестно",
  urlDiscoveryEmpty: "Подходящие URL не найдены",
  urlDiscoveryProbing: (done, total) => `Проверка URL (${done}/${total})...`,
  urlDiscoveryChapters: (count, estimated) => `${estimated ? "~" : ""}${count} гл.`,
  urlDiscoveryInLibrary: "В библиотеке",
  urlDiscoverySectionTitle: "Автопоиск URL",
  urlDiscoveryDefaultNonCanvas: "Фильтр без Canvas по умолчанию",
  urlDiscoveryCustomEndpoint: "Свой endpoint поиска",
  urlDiscoveryCustomKey: "API ключ поиска",
  aiTranslateTitle: "ИИ-перевод страниц",
  aiTranslateBtn: "Перевод",
  aiTranslateEnable: "Переводить главу",
  aiTranslateEngineLabel: "Движок перевода",
  aiEngineGoogle: "Google Переводчик (по умолчанию)",
  aiEngineLocalNmt: "Локальный ИИ (Qwen3.5 офлайн)",
  aiEngineLocalSlm: "Локальный SLM (127.0.0.1)",
  aiEngineGemini: "Google AI Studio (Gemini)",
  aiEngineGroq: "Groq (Сверхбыстрый)",
  aiEngineOpenRouter: "OpenRouter",
  aiSourceLangLabel: "Исходный язык",
  aiTargetLangLabel: "Целевой язык",
  aiLangAuto: "Автоопределение",
  aiTargetFollowApp: "Язык приложения",
  aiSwapLangs: "Поменять языки",
  aiDirectionLabel: "Направление чтения",
  aiDirectionAuto: "Авто",
  aiDirectionRtl: "Манга (RTL)",
  aiDirectionLtr: "Комикс / Манхва (LTR)",
  aiStyleLabel: "Стиль перевода",
  aiStyleNatural: "Естественный",
  aiStyleLiteral: "Дословный",
  aiStyleCasual: "Разговорный",
  aiHonorificsLabel: "Суффиксы (-сан, -кун)",
  aiHonorificsKeep: "Сохранять",
  aiHonorificsAdapt: "Адаптировать",
  aiUseChapterContext: "Контекст главы",
  aiSfxModeLabel: "Звуки (SFX)",
  aiSfxSkip: "Пропускать",
  aiSfxTranslate: "Переводить",
  aiOverlayModeLabel: "Отображение",
  aiOverlayReplace: "Заменить текст",
  aiOverlayPeek: "Нажатие — оригинал",
  aiOverlayOriginal: "Только оригинал",
  aiFontScaleLabel: (pct) => `Масштаб шрифта (${pct}%)`,
  aiMaskOpacityLabel: (pct) => `Непрозрачность маски (${pct}%)`,
  aiTriggerModeLabel: "Режим запуска",
  aiTriggerManual: "Вручную по страницам",
  aiTriggerAuto: "Автоперевод главы",
  aiAutoFallbackLabel: "Автооткат на Google Переводчик",
  aiApiKeyLabel: "API ключ",
  aiApiKeyPlaceholder: "Вставьте API ключ",
  aiModelPresetLabel: "Модель",
  aiCustomModelLabel: "Свой ID модели",
  aiFetchModelsBtn: "Загрузить модели / Проверить ключ",
  aiKeyValidToast: "API ключ подтверждён",
  aiOfflinePacksTitle: "Офлайн-модели ИИ (Qwen3.5)",
  aiOfflinePacksHint: "Модели не вшиты в APK. Загрузка в 1 нажатие покрывает все 12 языков.",
  aiNmtPackFastBadge: "Быстрый",
  aiNmtPackBalancedBadge: "Баланс",
  aiNmtPackAccurateBadge: "Точный",
  aiNmtPackActiveBadge: "Активна",
  aiNmtPackUseBtn: "Выбрать",
  aiNmtPackCancelBtn: "Отмена",
  aiNmtPackVerifying: "Проверка SHA-256...",
  aiNmtPackSpecLine: (size, ramGb, storageGb) =>
    `${size} · Реком.: ОЗУ ${ramGb} ГБ+, свободно ${storageGb} ГБ+`,
  aiNmtPackDeviceSpec: (ram, free) => `Устройство: ОЗУ ${ram} · свободно ${free}`,
  aiNmtPackLowRamWarn: (ramGb) => `Рекомендуется ОЗУ от ${ramGb} ГБ (возможны сбои памяти).`,
  aiNmtPackLowStorageWarn: (storageGb) => `Требуется минимум ${storageGb} ГБ свободной памяти.`,
  aiOcrPacksTitle: "Улучшенный OCR мелкого текста (PP-OCRv6)",
  aiOcrPacksHint: "ONNX-пакеты по запросу для мелкого шрифта 9-12px, вертикального японского, русского и тайского.",
  aiOcrActiveBadge: (engine) => (engine === "ppocr_v6" ? "Активно: PP-OCRv6" : "Активно: ML Kit"),
  aiDownloadPackBtn: "Скачать",
  aiDeletePackBtn: "Удалить",
  aiDownloadedBadge: "Готово",
  aiLocalSlmEndpointLabel: "URL локального SLM",
  aiLocalSlmSaveBtn: "Сохранить URL",
  aiClearCacheBtn: "Очистить кэш перевода",
  aiAdvancedOptions: "Дополнительные настройки",
  aiCacheClearedToast: (n) => `Очищено записей: ${n}`,
  aiRetranslatePageBtn: "Перевести страницу заново",
  aiSaveTranslatedPageBtn: "Сохранить переведённую страницу",
  aiSavedTranslatedToast: "Переведённая страница сохранена",
  aiRamExitTitle: "Освободите ОЗУ перед следующей главой",
  aiRamExitBody:
    "ИИ-перевод активен. Прямой переход между главами может переполнить память. Рекомендуем сначала выйти из этой главы для очистки ОЗУ, а затем открыть следующую.",
  aiRamExitConfirmBtn: "Выйти из главы (рекомендуется)",
  aiRamExitContinueBtn: "Отклонить и продолжить",
  aiGlossaryTitle: "Глоссарий манги",
  aiGlossarySrcPlaceholder: "Оригинал",
  aiGlossaryDstPlaceholder: "Перевод",
  aiGlossaryReadingPlaceholder: "Чтение (кана, опц.)",
  aiGlossaryAliasesPlaceholder: "Псевдонимы (через запятую)",
  aiGlossaryPendingBadge: "Ожидает",
  aiGlossaryLockLabel: "Закрепить",
  aiGlossaryMissingWarning: (names) => `Пропущены термины в переводе: ${names}`,
  aiGlossaryTypeCharacter: "Персонаж",
  aiGlossaryTypePlace: "Место",
  aiGlossaryTypeStructure: "Объект",
  aiGlossaryTypeOrg: "Организация",
  aiGlossaryTypeOther: "Другое",
  aiGlossaryAddBtn: "Добавить",
  aiPeekOriginalBtn: "Показать оригинал",
  aiFallbackNotice: "Откат: Google Переводчик",
  aiNoTextFound: "Текст не найден",
  aiTranslatingPage: "Перевод...",
  aiMissingApiKeyHint: "Введите API ключ для облачного движка (запросы не отправляются).",
  aiMissingLocalPackHint: (pack) => `Сначала скачайте локальную ИИ-модель: ${pack}`,
  aiDownloadNetworkLabel: "Сеть загрузки моделей",
  aiDownloadWifiOnly: "Только Wi-Fi",
  aiDownloadAnyNetwork: "Любая сеть (Wi-Fi / 4G / VPN)",
  aiGmsUnavailableHint: "Нет Google Play Services; загрузка офлайн-пакетов недоступна.",
  aiApplyKeyAndTranslateBtn: "Сохранить и перевести",
  aiInvalidApiKeyErr: "API ключ отклонён провайдером.",
  aiProviderForbiddenErr: "Провайдер отклонил доступ к модели или запросу (403).",
  aiInsufficientCreditsErr: "Недостаточно средств или квоты API (402).",
  aiModelNotFoundErr: "Выбранная модель недоступна у провайдера (404).",
  aiRateLimitedErr: "Превышен лимит запросов, повторите позже (429).",
  aiNetworkErr: "Ошибка сети при отправке запроса перевода.",
};

const V20_KO: V20Dictionary = {
  urlSuggestionsTitle: "URL 추천",
  urlNonCanvasOnly: "비-Canvas만",
  urlCanvasDirectBadge: "직접 이미지",
  urlCanvasProtectedBadge: "Canvas",
  urlCanvasUnknownBadge: "미확인",
  urlDiscoveryEmpty: "일치하는 URL이 없습니다",
  urlDiscoveryProbing: (done, total) => `URL 확인 중 (${done}/${total})...`,
  urlDiscoveryChapters: (count, estimated) => `${estimated ? "~" : ""}${count}화`,
  urlDiscoveryInLibrary: "서재에 있음",
  urlDiscoverySectionTitle: "URL 자동 탐색",
  urlDiscoveryDefaultNonCanvas: "비-Canvas 필터 기본 사용",
  urlDiscoveryCustomEndpoint: "사용자 지정 검색 엔드포인트",
  urlDiscoveryCustomKey: "사용자 지정 검색 API 키",
  aiTranslateTitle: "AI 이미지 번역",
  aiTranslateBtn: "번역",
  aiTranslateEnable: "이 화 번역",
  aiTranslateEngineLabel: "번역 엔진",
  aiEngineGoogle: "Google 번역 (기본)",
  aiEngineLocalNmt: "로컬 AI (Qwen3.5 오프라인)",
  aiEngineLocalSlm: "로컬 SLM (127.0.0.1)",
  aiEngineGemini: "Google AI Studio (Gemini)",
  aiEngineGroq: "Groq (초고속)",
  aiEngineOpenRouter: "OpenRouter",
  aiSourceLangLabel: "원본 언어",
  aiTargetLangLabel: "대상 언어",
  aiLangAuto: "자동 감지",
  aiTargetFollowApp: "앱 언어 따르기",
  aiSwapLangs: "언어 전환",
  aiDirectionLabel: "읽기 방향",
  aiDirectionAuto: "자동",
  aiDirectionRtl: "만화 (RTL)",
  aiDirectionLtr: "웹툰 / 코믹 (LTR)",
  aiStyleLabel: "번역 스타일",
  aiStyleNatural: "자연스럽게",
  aiStyleLiteral: "직역",
  aiStyleCasual: "구어체",
  aiHonorificsLabel: "호칭 (-상, -군)",
  aiHonorificsKeep: "유지",
  aiHonorificsAdapt: "의역",
  aiUseChapterContext: "이전 페이지 문맥 유지",
  aiSfxModeLabel: "효과음 (SFX)",
  aiSfxSkip: "건너뛰기",
  aiSfxTranslate: "번역",
  aiOverlayModeLabel: "오버레이 표시",
  aiOverlayReplace: "말풍선 치환",
  aiOverlayPeek: "탭하여 원문 보기",
  aiOverlayOriginal: "원본만",
  aiFontScaleLabel: (pct) => `글꼴 크기 (${pct}%)`,
  aiMaskOpacityLabel: (pct) => `마스크 불투명도 (${pct}%)`,
  aiTriggerModeLabel: "실행 방식",
  aiTriggerManual: "페이지별 수동",
  aiTriggerAuto: "화 자동 번역",
  aiAutoFallbackLabel: "오류 시 Google 번역으로 대체",
  aiApiKeyLabel: "API 키",
  aiApiKeyPlaceholder: "API 키 붙여넣기",
  aiModelPresetLabel: "모델",
  aiCustomModelLabel: "사용자 모델 ID",
  aiFetchModelsBtn: "모델 불러오기 / 키 테스트",
  aiKeyValidToast: "API 키 확인 완료",
  aiOfflinePacksTitle: "오프라인 AI 번역 팩 (Qwen3.5)",
  aiOfflinePacksHint: "APK에 모델 미포함. 원클릭 다운로드로 앱의 12개 언어를 모두 지원합니다.",
  aiNmtPackFastBadge: "가장 빠름",
  aiNmtPackBalancedBadge: "균형 추천",
  aiNmtPackAccurateBadge: "고정밀",
  aiNmtPackActiveBadge: "사용 중",
  aiNmtPackUseBtn: "선택",
  aiNmtPackCancelBtn: "취소",
  aiNmtPackVerifying: "SHA-256 검증 중...",
  aiNmtPackSpecLine: (size, ramGb, storageGb) =>
    `${size} · 권장: RAM ${ramGb} GB+, 여유 공간 ${storageGb} GB+`,
  aiNmtPackDeviceSpec: (ram, free) => `이 기기: RAM ${ram} · 여유 ${free}`,
  aiNmtPackLowRamWarn: (ramGb) => `권장 RAM은 ${ramGb} GB 이상입니다 (느려지거나 메모리 부족 가능).`,
  aiNmtPackLowStorageWarn: (storageGb) => `최소 ${storageGb} GB 이상의 여유 공간이 필요합니다.`,
  aiOcrPacksTitle: "작은 글자 강화 OCR (PP-OCRv6)",
  aiOcrPacksHint: "9-12px 작은 글자, 세로 일본어, 러시아어, 태국어 인식용 ONNX 팩을 선택 다운로드합니다.",
  aiOcrActiveBadge: (engine) => (engine === "ppocr_v6" ? "사용 중: PP-OCRv6" : "사용 중: ML Kit"),
  aiDownloadPackBtn: "다운로드",
  aiDeletePackBtn: "삭제",
  aiDownloadedBadge: "준비됨",
  aiLocalSlmEndpointLabel: "로컬 SLM 주소",
  aiLocalSlmSaveBtn: "저장",
  aiClearCacheBtn: "번역 캐시 삭제",
  aiAdvancedOptions: "고급 옵션",
  aiCacheClearedToast: (n) => `${n}개 캐시 항목 삭제됨`,
  aiRetranslatePageBtn: "이 페이지 다시 번역",
  aiSaveTranslatedPageBtn: "번역 이미지 저장",
  aiSavedTranslatedToast: "번역 이미지를 갤러리에 저장했습니다",
  aiRamExitTitle: "다음 화로 넘어가기 전에 RAM 정리",
  aiRamExitBody:
    "AI 번역이 켜져 있습니다. 바로 다음 화로 이동하면 메모리가 누적되어 RAM 부족이 발생할 수 있습니다. 현재 화를 먼저 나가 메모리를 비운 뒤 다음 화를 여는 것을 권장합니다.",
  aiRamExitConfirmBtn: "현재 화 나가기 (권장)",
  aiRamExitContinueBtn: "거절하고 계속 읽기",
  aiGlossaryTitle: "작품 용어집",
  aiGlossarySrcPlaceholder: "원문 용어",
  aiGlossaryDstPlaceholder: "번역 용어",
  aiGlossaryReadingPlaceholder: "읽기 (가나, 선택)",
  aiGlossaryAliasesPlaceholder: "별칭 (쉼표 구분)",
  aiGlossaryPendingBadge: "입력 대기",
  aiGlossaryLockLabel: "잠금",
  aiGlossaryMissingWarning: (names) => `번역에서 누락된 용어: ${names}`,
  aiGlossaryTypeCharacter: "인물",
  aiGlossaryTypePlace: "지명",
  aiGlossaryTypeStructure: "시설",
  aiGlossaryTypeOrg: "조직",
  aiGlossaryTypeOther: "기타",
  aiGlossaryAddBtn: "추가",
  aiPeekOriginalBtn: "원본 보기",
  aiFallbackNotice: "대체됨: Google 번역",
  aiNoTextFound: "대사가 감지되지 않음",
  aiTranslatingPage: "번역 중...",
  aiMissingApiKeyHint: "클라우드 엔진을 쓰려면 API 키를 입력하세요 (요청 미전송).",
  aiMissingLocalPackHint: (pack) => `로컬 AI 모델을 먼저 다운로드하세요: ${pack}`,
  aiDownloadNetworkLabel: "모델 다운로드 네트워크",
  aiDownloadWifiOnly: "Wi-Fi만",
  aiDownloadAnyNetwork: "모든 네트워크 (Wi-Fi / 데이터 / VPN)",
  aiGmsUnavailableHint: "Google Play 서비스가 없어 오프라인 팩을 받을 수 없습니다.",
  aiApplyKeyAndTranslateBtn: "저장 후 번역",
  aiInvalidApiKeyErr: "API 키가 유효하지 않거나 거부되었습니다.",
  aiProviderForbiddenErr: "공급자가 이 모델 또는 요청을 거부했습니다 (403).",
  aiInsufficientCreditsErr: "API 크레딧 또는 할당량이 부족합니다 (402).",
  aiModelNotFoundErr: "선택한 모델을 이 공급자에서 사용할 수 없습니다 (404).",
  aiRateLimitedErr: "요청 한도에 도달했습니다. 잠시 후 다시 시도하세요 (429).",
  aiNetworkErr: "번역 요청 전송 중 네트워크 오류가 발생했습니다.",
};

const V20_TH: V20Dictionary = {
  urlSuggestionsTitle: "แนะนำ URL",
  urlNonCanvasOnly: "เฉพาะไม่ใช่ Canvas",
  urlCanvasDirectBadge: "ภาพตรง",
  urlCanvasProtectedBadge: "Canvas",
  urlCanvasUnknownBadge: "ไม่ทราบ",
  urlDiscoveryEmpty: "ไม่พบ URL ที่ตรงกัน",
  urlDiscoveryProbing: (done, total) => `กำลังตรวจ URL (${done}/${total})...`,
  urlDiscoveryChapters: (count, estimated) => `${estimated ? "~" : ""}${count} ตอน`,
  urlDiscoveryInLibrary: "ในคลังแล้ว",
  urlDiscoverySectionTitle: "ค้นหา URL อัตโนมัติ",
  urlDiscoveryDefaultNonCanvas: "กรองไม่ใช้ Canvas เป็นค่าเริ่มต้น",
  urlDiscoveryCustomEndpoint: "Endpoint ค้นหาเอง",
  urlDiscoveryCustomKey: "API Key ค้นหาเอง",
  aiTranslateTitle: "แปลภาพมังงะด้วย AI",
  aiTranslateBtn: "แปลภาพ",
  aiTranslateEnable: "แปลตอนนี้",
  aiTranslateEngineLabel: "ตัวแปล",
  aiEngineGoogle: "Google แปลภาษา (ค่าเริ่มต้น)",
  aiEngineLocalNmt: "AI ออฟไลน์ (Qwen3.5)",
  aiEngineLocalSlm: "SLM ในเครื่อง (127.0.0.1)",
  aiEngineGemini: "Google AI Studio (Gemini)",
  aiEngineGroq: "Groq (เร็วมาก)",
  aiEngineOpenRouter: "OpenRouter",
  aiSourceLangLabel: "ภาษาต้นทาง",
  aiTargetLangLabel: "ภาษาปลายทาง",
  aiLangAuto: "ตรวจจับอัตโนมัติ",
  aiTargetFollowApp: "ตามภาษาแอป",
  aiSwapLangs: "สลับภาษา",
  aiDirectionLabel: "ทิศทางการอ่าน",
  aiDirectionAuto: "อัตโนมัติ",
  aiDirectionRtl: "มังงะ (ขวา→ซ้าย)",
  aiDirectionLtr: "การ์ตูน / มันฮวา (ซ้าย→ขวา)",
  aiStyleLabel: "สไตล์การแปล",
  aiStyleNatural: "เป็นธรรมชาติ",
  aiStyleLiteral: "ตรงตัว",
  aiStyleCasual: "กันเอง",
  aiHonorificsLabel: "คำลงท้าย (-ซัง, -คุง)",
  aiHonorificsKeep: "คงไว้",
  aiHonorificsAdapt: "ปรับตามภาษา",
  aiUseChapterContext: "จำบริบทหน้าก่อนหน้า",
  aiSfxModeLabel: "เสียงเอฟเฟกต์ (SFX)",
  aiSfxSkip: "ข้าม SFX",
  aiSfxTranslate: "แปล SFX",
  aiOverlayModeLabel: "การแสดงผล",
  aiOverlayReplace: "แทนที่คำพูด",
  aiOverlayPeek: "แตะบอลลูนเพื่อดูต้นฉบับ",
  aiOverlayOriginal: "แสดงภาพต้นฉบับ",
  aiFontScaleLabel: (pct) => `ขนาดอักษร (${pct}%)`,
  aiMaskOpacityLabel: (pct) => `ความทึบพื้นหลัง (${pct}%)`,
  aiTriggerModeLabel: "โหมดเริ่มแปล",
  aiTriggerManual: "กดแปลทีละหน้า",
  aiTriggerAuto: "แปลอัตโนมัติทั้งตอน",
  aiAutoFallbackLabel: "สลับไป Google แปลภาษาอัตโนมัติเมื่อพลาด",
  aiApiKeyLabel: "API Key",
  aiApiKeyPlaceholder: "วาง API key",
  aiModelPresetLabel: "โมเดล",
  aiCustomModelLabel: "Model ID กำหนดเอง",
  aiFetchModelsBtn: "โหลดโมเดล / ทดสอบ Key",
  aiKeyValidToast: "ยืนยัน API key แล้ว",
  aiOfflinePacksTitle: "โมเดล AI แปลออฟไลน์ (Qwen3.5)",
  aiOfflinePacksHint: "ไม่ฝังโมเดลใน APK โหลดในปุ่มเดียว รองรับครบทั้ง 12 ภาษาในแอป",
  aiNmtPackFastBadge: "เร็วที่สุด",
  aiNmtPackBalancedBadge: "สมดุล",
  aiNmtPackAccurateBadge: "แม่นยำสูง",
  aiNmtPackActiveBadge: "ใช้งานอยู่",
  aiNmtPackUseBtn: "เลือกใช้",
  aiNmtPackCancelBtn: "ยกเลิก",
  aiNmtPackVerifying: "กำลังตรวจ SHA-256...",
  aiNmtPackSpecLine: (size, ramGb, storageGb) =>
    `${size} · แนะนำ: RAM ${ramGb} GB+, พื้นที่ว่าง ${storageGb} GB+`,
  aiNmtPackDeviceSpec: (ram, free) => `เครื่องนี้: RAM ${ram} · ว่าง ${free}`,
  aiNmtPackLowRamWarn: (ramGb) => `แนะนำ RAM ${ramGb} GB ขึ้นไป (อาจช้าหรือแรมไม่พอ)`,
  aiNmtPackLowStorageWarn: (storageGb) => `ต้องมีพื้นที่ว่างอย่างน้อย ${storageGb} GB`,
  aiOcrPacksTitle: "OCR ตัวอักษรเล็กขั้นสูง (PP-OCRv6)",
  aiOcrPacksHint: "โหลดแพ็ก ONNX เพิ่มเติมเพื่ออ่านตัวอักษรเล็ก 9-12px ญี่ปุ่นแนวตั้ง รัสเซีย และไทยได้แม่นยำ",
  aiOcrActiveBadge: (engine) => (engine === "ppocr_v6" ? "ใช้งาน: PP-OCRv6" : "ใช้งาน: ML Kit"),
  aiDownloadPackBtn: "โหลด",
  aiDeletePackBtn: "ลบ",
  aiDownloadedBadge: "พร้อมใช้",
  aiLocalSlmEndpointLabel: "ที่อยู่ SLM ในเครื่อง",
  aiLocalSlmSaveBtn: "บันทึกที่อยู่",
  aiClearCacheBtn: "ล้างแคชการแปล",
  aiAdvancedOptions: "ตัวเลือกขั้นสูง",
  aiCacheClearedToast: (n) => `ล้างแคชแล้ว ${n} รายการ`,
  aiRetranslatePageBtn: "แปลหน้านี้อีกครั้ง",
  aiSaveTranslatedPageBtn: "บันทึกภาพที่แปลแล้ว",
  aiSavedTranslatedToast: "บันทึกภาพที่แปลลงคลังแล้ว",
  aiRamExitTitle: "ล้างหน่วยความจำก่อนข้ามตอนใหม่",
  aiRamExitBody:
    "กำลังเปิดแปลภาษา AI การเปลี่ยนตอนต่อเนื่องอาจทำให้หน่วยความจำเต็ม แนะนำให้ออกจากตอนนี้ก่อนเพื่อล้าง RAM แล้วค่อยเปิดตอนถัดไป",
  aiRamExitConfirmBtn: "ออกจากตอนนี้ (แนะนำ)",
  aiRamExitContinueBtn: "ปฏิเสธและอ่านต่อ",
  aiGlossaryTitle: "คำศัพท์เฉพาะเรื่อง",
  aiGlossarySrcPlaceholder: "คำต้นฉบับ",
  aiGlossaryDstPlaceholder: "คำแปล",
  aiGlossaryReadingPlaceholder: "คำอ่านคานะ (ไม่บังคับ)",
  aiGlossaryAliasesPlaceholder: "ชื่อเรียกอื่น (คั่นด้วยจุลภาค)",
  aiGlossaryPendingBadge: "รอกรอก",
  aiGlossaryLockLabel: "ล็อกคำศัพท์",
  aiGlossaryMissingWarning: (names) => `คำศัพท์ที่ขาดหายในคำแปล: ${names}`,
  aiGlossaryTypeCharacter: "ตัวละคร",
  aiGlossaryTypePlace: "สถานที่",
  aiGlossaryTypeStructure: "สิ่งปลูกสร้าง",
  aiGlossaryTypeOrg: "องค์กร",
  aiGlossaryTypeOther: "อื่นๆ",
  aiGlossaryAddBtn: "เพิ่ม",
  aiPeekOriginalBtn: "ดูภาพต้นฉบับ",
  aiFallbackNotice: "สลับกลับ: Google แปลภาษา",
  aiNoTextFound: "ไม่พบข้อความบนหน้า",
  aiTranslatingPage: "กำลังแปล...",
  aiMissingApiKeyHint: "กรุณาวาง API key ก่อนใช้งาน (ยังไม่มีการส่งคำขอ)",
  aiMissingLocalPackHint: (pack) => `กรุณาดาวน์โหลดโมเดล AI ออฟไลน์ก่อน: ${pack}`,
  aiDownloadNetworkLabel: "เครือข่ายดาวน์โหลดโมเดล",
  aiDownloadWifiOnly: "เฉพาะ Wi-Fi",
  aiDownloadAnyNetwork: "ทุกเครือข่าย (Wi-Fi / 4G / VPN)",
  aiGmsUnavailableHint: "ไม่พบ Google Play Services จึงโหลดแพ็กออฟไลน์ไม่ได้",
  aiApplyKeyAndTranslateBtn: "บันทึกและแปลทันที",
  aiInvalidApiKeyErr: "API key ไม่ถูกต้องหรือถูกผู้ให้บริการปฏิเสธ",
  aiProviderForbiddenErr: "ผู้ให้บริการปฏิเสธการเข้าถึงโมเดลหรือคำขอนี้ (403)",
  aiInsufficientCreditsErr: "เครดิตหรือโควตา API ไม่เพียงพอ (402)",
  aiModelNotFoundErr: "โมเดลที่เลือกไม่พร้อมใช้งานบนผู้ให้บริการนี้ (404)",
  aiRateLimitedErr: "ถึงขีดจำกัดคำขอแล้ว โปรดลองใหม่ภายหลัง (429)",
  aiNetworkErr: "เกิดข้อผิดพลาดเครือข่ายขณะส่งคำขอแปล",
};

const V20_DICTIONARIES: Record<Language, V20Dictionary> = {
  en: V20_EN,
  vi: V20_VI,
  zh: V20_ZH,
  ja: V20_JA,
  ru: V20_RU,
  ko: V20_KO,
  th: V20_TH,
};

interface V21Dictionary {
  storageCleanupSection: string;
  storageOverviewDesc: (size: string, mangaCount: number, sourceCount: number) => string;
  storageCleanupItemBtn: string;
  storageCleanupAllMangaBtn: string;
  storageCleanupAllSourcesBtn: string;
  storageMangaClearedToast: string;
  storageSourceClearedToast: string;
  storageAllMangaClearedToast: string;
  storageAllSourcesClearedToast: string;
  storageMangaEmpty: string;
  storageSourcesEmpty: string;
  storageSourceMangaCount: (count: number) => string;
  storageMangaBadgeBookmarked: string;
  storageMangaBadgeHistory: string;
  storageMangaBadgeHidden: string;
  storageCleanupMangaConfirmHint: string;
  storageCleanupSourceConfirmHint: string;
}

const V21_EN: V21Dictionary = {
  storageCleanupSection: "Library & Source Cleanup",
  storageOverviewDesc: (size, mangaCount, sourceCount) =>
    `${size} · ${mangaCount} ${mangaCount === 1 ? "title" : "titles"} · ${sourceCount} ${sourceCount === 1 ? "source" : "sources"}`,
  storageCleanupItemBtn: "Clean",
  storageCleanupAllMangaBtn: "Clean all manga",
  storageCleanupAllSourcesBtn: "Clean all sources",
  storageMangaClearedToast: "Manga data removed.",
  storageSourceClearedToast: "Saved source removed.",
  storageAllMangaClearedToast: "All manga data removed.",
  storageAllSourcesClearedToast: "All saved sources removed.",
  storageMangaEmpty: "No saved manga.",
  storageSourcesEmpty: "No saved sources.",
  storageSourceMangaCount: (count) =>
    `${count} ${count === 1 ? "title" : "titles"} kept`,
  storageMangaBadgeBookmarked: "Bookmarked",
  storageMangaBadgeHistory: "Home & History",
  storageMangaBadgeHidden: "Hidden",
  storageCleanupMangaConfirmHint: "Removes cover, history, Home entry, and bookmark.",
  storageCleanupSourceConfirmHint:
    "Removes this saved source only. Manga stay saved and restore the source when read.",
};

const V21_VI: V21Dictionary = {
  storageCleanupSection: "Dọn dữ liệu truyện & nguồn",
  storageOverviewDesc: (size, mangaCount, sourceCount) =>
    `${size} · ${mangaCount} truyện · ${sourceCount} nguồn`,
  storageCleanupItemBtn: "Dọn",
  storageCleanupAllMangaBtn: "Dọn toàn bộ truyện",
  storageCleanupAllSourcesBtn: "Dọn toàn bộ nguồn",
  storageMangaClearedToast: "Đã dọn sạch dữ liệu truyện.",
  storageSourceClearedToast: "Đã xóa nguồn đã lưu.",
  storageAllMangaClearedToast: "Đã dọn toàn bộ dữ liệu truyện.",
  storageAllSourcesClearedToast: "Đã xóa toàn bộ nguồn đã lưu.",
  storageMangaEmpty: "Chưa có truyện nào trong dữ liệu.",
  storageSourcesEmpty: "Chưa có nguồn nào đã lưu.",
  storageSourceMangaCount: (count) => `Giữ nguyên ${count} truyện`,
  storageMangaBadgeBookmarked: "Dấu trang",
  storageMangaBadgeHistory: "Trang chủ & Lịch sử",
  storageMangaBadgeHidden: "Đã ẩn",
  storageCleanupMangaConfirmHint: "Xóa bìa, lịch sử, thẻ ở Trang chủ và dấu trang.",
  storageCleanupSourceConfirmHint:
    "Chỉ xóa nguồn đã lưu. Truyện vẫn giữ nguyên và tự khôi phục nguồn khi bấm đọc.",
};

const V21_ZH: V21Dictionary = {
  storageCleanupSection: "漫画与来源清理",
  storageOverviewDesc: (size, mangaCount, sourceCount) =>
    `${size} · ${mangaCount} 部漫画 · ${sourceCount} 个来源`,
  storageCleanupItemBtn: "清理",
  storageCleanupAllMangaBtn: "清理全部漫画",
  storageCleanupAllSourcesBtn: "清理全部来源",
  storageMangaClearedToast: "已清理漫画数据。",
  storageSourceClearedToast: "已移除已保存来源。",
  storageAllMangaClearedToast: "已清理全部漫画数据。",
  storageAllSourcesClearedToast: "已移除全部已保存来源。",
  storageMangaEmpty: "暂无已保存的漫画。",
  storageSourcesEmpty: "暂无已保存的来源。",
  storageSourceMangaCount: (count) => `保留 ${count} 部漫画`,
  storageMangaBadgeBookmarked: "书签",
  storageMangaBadgeHistory: "主页与历史",
  storageMangaBadgeHidden: "已隐藏",
  storageCleanupMangaConfirmHint: "将删除封面、阅读历史、主页卡片与书签。",
  storageCleanupSourceConfirmHint: "仅移除该已保存来源，漫画将保留并在阅读时自动恢复来源。",
};

const V21_JA: V21Dictionary = {
  storageCleanupSection: "作品とソースの整理",
  storageOverviewDesc: (size, mangaCount, sourceCount) =>
    `${size} · ${mangaCount} 作品 · ${sourceCount} ソース`,
  storageCleanupItemBtn: "削除",
  storageCleanupAllMangaBtn: "すべての作品を削除",
  storageCleanupAllSourcesBtn: "すべてのソースを削除",
  storageMangaClearedToast: "作品データを削除しました。",
  storageSourceClearedToast: "保存済みソースを削除しました。",
  storageAllMangaClearedToast: "すべての作品データを削除しました。",
  storageAllSourcesClearedToast: "すべての保存済みソースを削除しました。",
  storageMangaEmpty: "保存された作品はありません。",
  storageSourcesEmpty: "保存されたソースはありません。",
  storageSourceMangaCount: (count) => `${count} 作品を保持`,
  storageMangaBadgeBookmarked: "ブックマーク",
  storageMangaBadgeHistory: "ホーム・履歴",
  storageMangaBadgeHidden: "非表示",
  storageCleanupMangaConfirmHint: "表紙・履歴・ホーム表示・ブックマークをすべて削除します。",
  storageCleanupSourceConfirmHint:
    "保存済みソースのみ削除します。作品は保持され、読むとソースが再登録されます。",
};

const V21_RU: V21Dictionary = {
  storageCleanupSection: "Очистка манги и источников",
  storageOverviewDesc: (size, mangaCount, sourceCount) =>
    `${size} · ${mangaCount} манг · ${sourceCount} источников`,
  storageCleanupItemBtn: "Очистить",
  storageCleanupAllMangaBtn: "Удалить всю мангу",
  storageCleanupAllSourcesBtn: "Удалить все источники",
  storageMangaClearedToast: "Данные манги удалены.",
  storageSourceClearedToast: "Сохраненный источник удален.",
  storageAllMangaClearedToast: "Все данные манги удалены.",
  storageAllSourcesClearedToast: "Все сохраненные источники удалены.",
  storageMangaEmpty: "Сохраненной манги нет.",
  storageSourcesEmpty: "Сохраненных источников нет.",
  storageSourceMangaCount: (count) => `Сохранено манг: ${count}`,
  storageMangaBadgeBookmarked: "Закладки",
  storageMangaBadgeHistory: "Главная и история",
  storageMangaBadgeHidden: "Скрыто",
  storageCleanupMangaConfirmHint: "Удалит обложку, историю, карточку на Главной и закладку.",
  storageCleanupSourceConfirmHint:
    "Удалит только сохраненный источник. Манга останется и восстановит источник при чтении.",
};

const V21_KO: V21Dictionary = {
  storageCleanupSection: "작품 및 소스 정리",
  storageOverviewDesc: (size, mangaCount, sourceCount) =>
    `${size} · ${mangaCount}개 작품 · ${sourceCount}개 소스`,
  storageCleanupItemBtn: "정리",
  storageCleanupAllMangaBtn: "모든 작품 정리",
  storageCleanupAllSourcesBtn: "모든 소스 정리",
  storageMangaClearedToast: "작품 데이터를 삭제했습니다.",
  storageSourceClearedToast: "저장된 소스를 삭제했습니다.",
  storageAllMangaClearedToast: "모든 작품 데이터를 삭제했습니다.",
  storageAllSourcesClearedToast: "모든 저장된 소스를 삭제했습니다.",
  storageMangaEmpty: "저장된 작품이 없습니다.",
  storageSourcesEmpty: "저장된 소스가 없습니다.",
  storageSourceMangaCount: (count) => `작품 ${count}개 유지`,
  storageMangaBadgeBookmarked: "북마크",
  storageMangaBadgeHistory: "홈 및 기록",
  storageMangaBadgeHidden: "숨김",
  storageCleanupMangaConfirmHint: "표지, 기록, 홈 항목, 북마크가 모두 삭제됩니다.",
  storageCleanupSourceConfirmHint:
    "저장된 소스만 삭제합니다. 작품은 유지되며 읽을 때 소스가 다시 나타납니다.",
};

const V21_TH: V21Dictionary = {
  storageCleanupSection: "ล้างข้อมูลเรื่องและแหล่ง",
  storageOverviewDesc: (size, mangaCount, sourceCount) =>
    `${size} · ${mangaCount} เรื่อง · ${sourceCount} แหล่ง`,
  storageCleanupItemBtn: "ล้าง",
  storageCleanupAllMangaBtn: "ล้างเรื่องทั้งหมด",
  storageCleanupAllSourcesBtn: "ล้างแหล่งทั้งหมด",
  storageMangaClearedToast: "ลบข้อมูลเรื่องแล้ว",
  storageSourceClearedToast: "ลบแหล่งที่บันทึกแล้ว",
  storageAllMangaClearedToast: "ลบข้อมูลเรื่องทั้งหมดแล้ว",
  storageAllSourcesClearedToast: "ลบแหล่งที่บันทึกทั้งหมดแล้ว",
  storageMangaEmpty: "ยังไม่มีเรื่องที่บันทึกไว้",
  storageSourcesEmpty: "ยังไม่มีแหล่งที่บันทึกไว้",
  storageSourceMangaCount: (count) => `เก็บไว้ ${count} เรื่อง`,
  storageMangaBadgeBookmarked: "บุ๊กมาร์ก",
  storageMangaBadgeHistory: "หน้าแรกและประวัติ",
  storageMangaBadgeHidden: "ซ่อนอยู่",
  storageCleanupMangaConfirmHint: "จะลบปก ประวัติ รายการหน้าแรก และบุ๊กมาร์กทั้งหมด",
  storageCleanupSourceConfirmHint:
    "ลบเฉพาะแหล่งที่บันทึกไว้ ตัวเรื่องจะยังอยู่และกู้คืนแหล่งเมื่อเปิดอ่าน",
};

const V21_DICTIONARIES: Record<Language, V21Dictionary> = {
  en: V21_EN,
  vi: V21_VI,
  zh: V21_ZH,
  ja: V21_JA,
  ru: V21_RU,
  ko: V21_KO,
  th: V21_TH,
};

interface V22Dictionary {
  loginSessionsSection: string;
  loginSessionsEmpty: string;
  loginSessionLogoutBtn: string;
  loginSessionClearAllBtn: string;
  loginSessionLoggedOutToast: (domain: string) => string;
  loginSessionClearedAllToast: string;
  loginSessionClearFailedToast: string;
  loginSessionSavedAt: (date: string) => string;
}

const V22_EN: V22Dictionary = {
  loginSessionsSection: "Web login sessions",
  loginSessionsEmpty: "No signed-in domains.",
  loginSessionLogoutBtn: "Log out",
  loginSessionClearAllBtn: "Clear all",
  loginSessionLoggedOutToast: (domain) => `Signed out of ${domain}.`,
  loginSessionClearedAllToast: "Cleared all web login sessions.",
  loginSessionClearFailedToast: "Could not clear login session.",
  loginSessionSavedAt: (date) => `Saved ${date}`,
};

const V22_VI: V22Dictionary = {
  loginSessionsSection: "Phiên đăng nhập trang",
  loginSessionsEmpty: "Chưa có tên miền nào đang đăng nhập.",
  loginSessionLogoutBtn: "Đăng xuất",
  loginSessionClearAllBtn: "Xóa tất cả",
  loginSessionLoggedOutToast: (domain) => `Đã đăng xuất khỏi ${domain}.`,
  loginSessionClearedAllToast: "Đã xóa toàn bộ phiên đăng nhập.",
  loginSessionClearFailedToast: "Không thể xóa phiên đăng nhập.",
  loginSessionSavedAt: (date) => `Lưu lúc ${date}`,
};

const V22_ZH: V22Dictionary = {
  loginSessionsSection: "网页登录会话",
  loginSessionsEmpty: "暂无已登录域名。",
  loginSessionLogoutBtn: "退出登录",
  loginSessionClearAllBtn: "清除全部",
  loginSessionLoggedOutToast: (domain) => `已退出 ${domain} 登录。`,
  loginSessionClearedAllToast: "已清除全部网页登录会话。",
  loginSessionClearFailedToast: "无法清除登录会话。",
  loginSessionSavedAt: (date) => `保存于 ${date}`,
};

const V22_JA: V22Dictionary = {
  loginSessionsSection: "Webログインセッション",
  loginSessionsEmpty: "ログイン済みのドメインはありません。",
  loginSessionLogoutBtn: "ログアウト",
  loginSessionClearAllBtn: "すべて削除",
  loginSessionLoggedOutToast: (domain) => `${domain} からログアウトしました。`,
  loginSessionClearedAllToast: "すべてのログインセッションを削除しました。",
  loginSessionClearFailedToast: "ログインセッションを削除できませんでした。",
  loginSessionSavedAt: (date) => `保存: ${date}`,
};

const V22_RU: V22Dictionary = {
  loginSessionsSection: "Веб-сессии входа",
  loginSessionsEmpty: "Нет сохранённых доменов.",
  loginSessionLogoutBtn: "Выйти",
  loginSessionClearAllBtn: "Очистить всё",
  loginSessionLoggedOutToast: (domain) => `Выход из ${domain} выполнен.`,
  loginSessionClearedAllToast: "Все сессии входа удалены.",
  loginSessionClearFailedToast: "Не удалось удалить сессию входа.",
  loginSessionSavedAt: (date) => `Сохранено ${date}`,
};

const V22_KO: V22Dictionary = {
  loginSessionsSection: "웹 로그인 세션",
  loginSessionsEmpty: "로그인된 도메인이 없습니다.",
  loginSessionLogoutBtn: "로그아웃",
  loginSessionClearAllBtn: "모두 삭제",
  loginSessionLoggedOutToast: (domain) => `${domain}에서 로그아웃했습니다.`,
  loginSessionClearedAllToast: "모든 로그인 세션을 삭제했습니다.",
  loginSessionClearFailedToast: "로그인 세션을 삭제하지 못했습니다.",
  loginSessionSavedAt: (date) => `저장: ${date}`,
};

const V22_TH: V22Dictionary = {
  loginSessionsSection: "เซสชันเข้าสู่ระบบเว็บ",
  loginSessionsEmpty: "ยังไม่มีโดเมนที่เข้าสู่ระบบไว้",
  loginSessionLogoutBtn: "ออกจากระบบ",
  loginSessionClearAllBtn: "ล้างทั้งหมด",
  loginSessionLoggedOutToast: (domain) => `ออกจากระบบ ${domain} แล้ว`,
  loginSessionClearedAllToast: "ล้างเซสชันเข้าสู่ระบบทั้งหมดแล้ว",
  loginSessionClearFailedToast: "ไม่สามารถล้างเซสชันเข้าสู่ระบบได้",
  loginSessionSavedAt: (date) => `บันทึกเมื่อ ${date}`,
};

const V22_DICTIONARIES: Record<Language, V22Dictionary> = {
  en: V22_EN,
  vi: V22_VI,
  zh: V22_ZH,
  ja: V22_JA,
  ru: V22_RU,
  ko: V22_KO,
  th: V22_TH,
};

interface V23Dictionary {
  a11yBatterySaverTitle: string;
  a11yBatterySaverDesc: string;
  a11yBatterySaverOff: string;
  a11yBatterySaverOn: string;
  a11yBatterySaverFps60: string;
  a11yBatterySaverFps30: string;
  a11yAutoBatterySaverTitle: string;
  a11yBatterySaverAiLockedHint: string;
  updatesWifiOnlyLabel: string;
  updatesSkipCompletedLabel: string;
  bgPermModalTitle: string;
  bgPermModalDesc: string;
  bgPermNotifTitle: string;
  bgPermBatteryTitle: string;
  bgPermEnabledBadge: string;
  bgPermEnableBtn: string;
  bgPermSkipBtn: string;
  bgPermDoneBtn: string;
  notifActionRequiredBadge: string;
  notifVerifyNowBtn: string;
  notifErrorSummaryTitle: (count: number) => string;
  notifErrorCaptcha: string;
  notifErrorRateLimited: string;
  notifErrorLogin: string;
  notifErrorPaid: string;
  notifErrorNotFound: string;
  notifErrorTimeout: string;
  notifErrorNetwork: string;
  notifErrorParseEmpty: string;
  notifErrorOther: string;
}

const V23_EN: V23Dictionary = {
  a11yBatterySaverTitle: "Battery saver",
  a11yBatterySaverDesc:
    "Caps FPS (60/30), background checks, network speed, and local AI to NMT Fast without turning off animations.",
  a11yBatterySaverOff: "Off",
  a11yBatterySaverOn: "On",
  a11yBatterySaverFps60: "60",
  a11yBatterySaverFps30: "30",
  a11yAutoBatterySaverTitle: "Follow Android Battery Saver",
  a11yBatterySaverAiLockedHint: "Battery saver active: NMT Fast only",
  updatesWifiOnlyLabel: "Background updates on Wi-Fi only",
  updatesSkipCompletedLabel: "Skip completed manga on auto-check",
  bgPermModalTitle: "Background chapter alerts",
  bgPermModalDesc:
    "Enable notifications and background access so RtMaga can alert you about new chapters. Background checks stay strictly capped to save battery.",
  bgPermNotifTitle: "Notifications",
  bgPermBatteryTitle: "Background updates",
  bgPermEnabledBadge: "Enabled",
  bgPermEnableBtn: "Enable",
  bgPermSkipBtn: "Skip",
  bgPermDoneBtn: "Done",
  notifActionRequiredBadge: "Action needed",
  notifVerifyNowBtn: "Verify",
  notifErrorSummaryTitle: (count) => `${count} manga failed to update`,
  notifErrorCaptcha: "Anti-bot / Captcha verification required",
  notifErrorRateLimited: "Rate limited by source (429)",
  notifErrorLogin: "Login required",
  notifErrorPaid: "Paid or locked content",
  notifErrorNotFound: "Page not found (404)",
  notifErrorTimeout: "Request timed out",
  notifErrorNetwork: "Network or ISP blocked",
  notifErrorParseEmpty: "Could not read chapter list",
  notifErrorOther: "Update check failed",
};

const V23_VI: V23Dictionary = {
  a11yBatterySaverTitle: "Chế độ tiết kiệm pin",
  a11yBatterySaverDesc:
    "Giới hạn FPS (60/30), tải nền, tốc độ mạng và chỉ dùng NMT Fast mà không tắt animation.",
  a11yBatterySaverOff: "Tắt",
  a11yBatterySaverOn: "Bật",
  a11yBatterySaverFps60: "60",
  a11yBatterySaverFps30: "30",
  a11yAutoBatterySaverTitle: "Tự bật theo Tiết kiệm pin Android",
  a11yBatterySaverAiLockedHint: "Đang bật tiết kiệm pin: chỉ dùng NMT Fast",
  updatesWifiOnlyLabel: "Chỉ cập nhật nền khi có Wi-Fi",
  updatesSkipCompletedLabel: "Bỏ qua truyện đã hoàn thành khi tự kiểm tra",
  bgPermModalTitle: "Bật thông báo chương mới",
  bgPermModalDesc:
    "Cho phép thông báo và chạy nền nhẹ để RtMaga báo khi có chương mới. Tải nền luôn được giới hạn để tránh hao pin.",
  bgPermNotifTitle: "Quyền thông báo",
  bgPermBatteryTitle: "Cho phép chạy nền",
  bgPermEnabledBadge: "Đã bật",
  bgPermEnableBtn: "Bật",
  bgPermSkipBtn: "Bỏ qua",
  bgPermDoneBtn: "Xong",
  notifActionRequiredBadge: "Cần xác minh",
  notifVerifyNowBtn: "Xác minh",
  notifErrorSummaryTitle: (count) => `${count} truyện lỗi cập nhật`,
  notifErrorCaptcha: "Cần xác minh chống bot / Captcha",
  notifErrorRateLimited: "Bị giới hạn tốc độ (429)",
  notifErrorLogin: "Cần đăng nhập",
  notifErrorPaid: "Nội dung trả phí",
  notifErrorNotFound: "Không tìm thấy trang (404)",
  notifErrorTimeout: "Hết thời gian chờ",
  notifErrorNetwork: "Lỗi mạng hoặc bị chặn",
  notifErrorParseEmpty: "Không đọc được danh sách chương",
  notifErrorOther: "Lỗi kiểm tra chương mới",
};

const V23_ZH: V23Dictionary = {
  a11yBatterySaverTitle: "省电模式",
  a11yBatterySaverDesc:
    "限制 FPS（60/30）、后台任务、网速并将本地翻译限制为 NMT Fast，不关闭动画。",
  a11yBatterySaverOff: "关闭",
  a11yBatterySaverOn: "开启",
  a11yBatterySaverFps60: "60",
  a11yBatterySaverFps30: "30",
  a11yAutoBatterySaverTitle: "跟随 Android 省电模式",
  a11yBatterySaverAiLockedHint: "省电模式已开启：仅可使用 NMT Fast",
  updatesWifiOnlyLabel: "仅在 Wi-Fi 下后台检查更新",
  updatesSkipCompletedLabel: "自动检查时跳过已完结漫画",
  bgPermModalTitle: "开启新章节提醒",
  bgPermModalDesc:
    "开启通知和后台运行权限以便及时收到新章节提醒。后台负载严格受限以节省电量。",
  bgPermNotifTitle: "通知权限",
  bgPermBatteryTitle: "后台运行",
  bgPermEnabledBadge: "已开启",
  bgPermEnableBtn: "开启",
  bgPermSkipBtn: "跳过",
  bgPermDoneBtn: "完成",
  notifActionRequiredBadge: "需要验证",
  notifVerifyNowBtn: "验证",
  notifErrorSummaryTitle: (count) => `${count} 部漫画更新检查失败`,
  notifErrorCaptcha: "需要反机器人 / 验证码验证",
  notifErrorRateLimited: "源站限流 (429)",
  notifErrorLogin: "需要登录",
  notifErrorPaid: "付费或锁定内容",
  notifErrorNotFound: "页面不存在 (404)",
  notifErrorTimeout: "请求超时",
  notifErrorNetwork: "网络错误或被屏蔽",
  notifErrorParseEmpty: "无法解析章节列表",
  notifErrorOther: "检查更新失败",
};

const V23_JA: V23Dictionary = {
  a11yBatterySaverTitle: "バッテリーセーバー",
  a11yBatterySaverDesc:
    "アニメーションを維持したまま FPS（60/30）、バックグラウンド負荷、通信速度、ローカル翻訳を NMT Fast に制限します。",
  a11yBatterySaverOff: "オフ",
  a11yBatterySaverOn: "オン",
  a11yBatterySaverFps60: "60",
  a11yBatterySaverFps30: "30",
  a11yAutoBatterySaverTitle: "Android のバッテリーセーバーに連動",
  a11yBatterySaverAiLockedHint: "省電力モード中：NMT Fast のみ利用可能",
  updatesWifiOnlyLabel: "Wi-Fi 接続時のみバックグラウンド更新",
  updatesSkipCompletedLabel: "自動確認時に完結作品をスキップ",
  bgPermModalTitle: "新着チャプター通知の設定",
  bgPermModalDesc:
    "新着チャプターを知らせるため、通知とバックグラウンド動作を許可してください。負荷は省電力向けに制限されます。",
  bgPermNotifTitle: "通知",
  bgPermBatteryTitle: "バックグラウンド更新",
  bgPermEnabledBadge: "有効",
  bgPermEnableBtn: "有効にする",
  bgPermSkipBtn: "スキップ",
  bgPermDoneBtn: "完了",
  notifActionRequiredBadge: "確認が必要",
  notifVerifyNowBtn: "確認",
  notifErrorSummaryTitle: (count) => `${count}作品の更新確認に失敗しました`,
  notifErrorCaptcha: "ボット対策 / Captcha の確認が必要",
  notifErrorRateLimited: "アクセス制限 (429)",
  notifErrorLogin: "ログインが必要",
  notifErrorPaid: "有料またはロックされたコンテンツ",
  notifErrorNotFound: "ページが見つかりません (404)",
  notifErrorTimeout: "タイムアウトしました",
  notifErrorNetwork: "ネットワークエラーまたはブロック",
  notifErrorParseEmpty: "チャプター一覧を読み取れませんでした",
  notifErrorOther: "更新確認に失敗しました",
};

const V23_RU: V23Dictionary = {
  a11yBatterySaverTitle: "Экономия заряда",
  a11yBatterySaverDesc:
    "Ограничивает FPS (60/30), фоновую нагрузку, скорость сети и локальный перевод до NMT Fast без отключения анимаций.",
  a11yBatterySaverOff: "Выкл",
  a11yBatterySaverOn: "Вкл",
  a11yBatterySaverFps60: "60",
  a11yBatterySaverFps30: "30",
  a11yAutoBatterySaverTitle: "Синхронизация с режимом энергосбережения Android",
  a11yBatterySaverAiLockedHint: "Экономия заряда: доступен только NMT Fast",
  updatesWifiOnlyLabel: "Фоновое обновление только по Wi-Fi",
  updatesSkipCompletedLabel: "Пропускать завершённые при автопроверке",
  bgPermModalTitle: "Уведомления о новых главах",
  bgPermModalDesc:
    "Разрешите уведомления и фоновую работу, чтобы RtMaga сообщал о новых главах. Фоновая нагрузка строго ограничена.",
  bgPermNotifTitle: "Уведомления",
  bgPermBatteryTitle: "Фоновая проверка",
  bgPermEnabledBadge: "Включено",
  bgPermEnableBtn: "Включить",
  bgPermSkipBtn: "Пропустить",
  bgPermDoneBtn: "Готово",
  notifActionRequiredBadge: "Требуется проверка",
  notifVerifyNowBtn: "Проверить",
  notifErrorSummaryTitle: (count) => `Не удалось обновить: ${count}`,
  notifErrorCaptcha: "Требуется проверка Captcha / антибот",
  notifErrorRateLimited: "Превышен лимит запросов (429)",
  notifErrorLogin: "Требуется вход",
  notifErrorPaid: "Платный или закрытый контент",
  notifErrorNotFound: "Страница не найдена (404)",
  notifErrorTimeout: "Превышено время ожидания",
  notifErrorNetwork: "Ошибка сети или блокировка",
  notifErrorParseEmpty: "Не удалось прочитать список глав",
  notifErrorOther: "Ошибка проверки обновлений",
};

const V23_KO: V23Dictionary = {
  a11yBatterySaverTitle: "배터리 절약 모드",
  a11yBatterySaverDesc:
    "애니메이션을 끄지 않고 FPS(60/30), 백그라운드 작업, 네트워크 속도, 로컬 번역을 NMT Fast로 제한합니다.",
  a11yBatterySaverOff: "꺼짐",
  a11yBatterySaverOn: "켜짐",
  a11yBatterySaverFps60: "60",
  a11yBatterySaverFps30: "30",
  a11yAutoBatterySaverTitle: "Android 배터리 절약 모드 자동 연동",
  a11yBatterySaverAiLockedHint: "배터리 절약 중: NMT Fast만 사용 가능",
  updatesWifiOnlyLabel: "Wi-Fi에서만 백그라운드 업데이트",
  updatesSkipCompletedLabel: "자동 확인 시 완결 작품 건너뛰기",
  bgPermModalTitle: "새 챕터 알림 설정",
  bgPermModalDesc:
    "새 챕터가 올라오면 알려드릴 수 있도록 알림과 백그라운드 실행을 허용해 주세요. 백그라운드 부하는 절전 기준으로 제한됩니다.",
  bgPermNotifTitle: "알림",
  bgPermBatteryTitle: "백그라운드 업데이트",
  bgPermEnabledBadge: "허용됨",
  bgPermEnableBtn: "허용",
  bgPermSkipBtn: "건너뛰기",
  bgPermDoneBtn: "완료",
  notifActionRequiredBadge: "확인 필요",
  notifVerifyNowBtn: "확인",
  notifErrorSummaryTitle: (count) => `업데이트 확인 실패: ${count}개`,
  notifErrorCaptcha: "봇 방지 / Captcha 확인 필요",
  notifErrorRateLimited: "요청 제한됨 (429)",
  notifErrorLogin: "로그인 필요",
  notifErrorPaid: "유료 또는 잠긴 콘텐츠",
  notifErrorNotFound: "페이지를 찾을 수 없음 (404)",
  notifErrorTimeout: "요청 시간 초과",
  notifErrorNetwork: "네트워크 오류 또는 차단됨",
  notifErrorParseEmpty: "챕터 목록을 읽지 못했습니다",
  notifErrorOther: "업데이트 확인 실패",
};

const V23_TH: V23Dictionary = {
  a11yBatterySaverTitle: "โหมดประหยัดแบตเตอรี่",
  a11yBatterySaverDesc:
    "จำกัด FPS (60/30), งานเบื้องหลัง, ความเร็วเน็ต และแปลออฟไลน์เฉพาะ NMT Fast โดยไม่ปิดแอนิเมชัน",
  a11yBatterySaverOff: "ปิด",
  a11yBatterySaverOn: "เปิด",
  a11yBatterySaverFps60: "60",
  a11yBatterySaverFps30: "30",
  a11yAutoBatterySaverTitle: "เปิดอัตโนมัติตามโหมดประหยัดแบต Android",
  a11yBatterySaverAiLockedHint: "โหมดประหยัดแบตทำงาน: ใช้ได้เฉพาะ NMT Fast",
  updatesWifiOnlyLabel: "อัปเดตเบื้องหลังเฉพาะเมื่อใช้ Wi-Fi",
  updatesSkipCompletedLabel: "ข้ามเรื่องที่จบแล้วเมื่อตรวจอัตโนมัติ",
  bgPermModalTitle: "เปิดการแจ้งเตือนตอนใหม่",
  bgPermModalDesc:
    "อนุญาตการแจ้งเตือนและการทำงานเบื้องหลังเพื่อให้ RtMaga แจ้งเมื่อมีตอนใหม่ โดยจำกัดภาระเบื้องหลังเพื่อประหยัดแบต",
  bgPermNotifTitle: "การแจ้งเตือน",
  bgPermBatteryTitle: "อัปเดตเบื้องหลัง",
  bgPermEnabledBadge: "เปิดแล้ว",
  bgPermEnableBtn: "เปิด",
  bgPermSkipBtn: "ข้าม",
  bgPermDoneBtn: "เสร็จสิ้น",
  notifActionRequiredBadge: "ต้องยืนยัน",
  notifVerifyNowBtn: "ยืนยัน",
  notifErrorSummaryTitle: (count) => `อัปเดตไม่สำเร็จ ${count} เรื่อง`,
  notifErrorCaptcha: "ต้องยืนยันตัวตน / Captcha",
  notifErrorRateLimited: "ถูกจำกัดความเร็ว (429)",
  notifErrorLogin: "ต้องเข้าสู่ระบบ",
  notifErrorPaid: "เนื้อหาแบบเสียเงิน",
  notifErrorNotFound: "ไม่พบหน้า (404)",
  notifErrorTimeout: "หมดเวลาการเชื่อมต่อ",
  notifErrorNetwork: "เครือข่ายขัดข้องหรือถูกบล็อก",
  notifErrorParseEmpty: "ไม่สามารถอ่านรายชื่อตอนได้",
  notifErrorOther: "ตรวจสอบตอนใหม่ไม่สำเร็จ",
};

const V23_DICTIONARIES: Record<Language, V23Dictionary> = {
  en: V23_EN,
  vi: V23_VI,
  zh: V23_ZH,
  ja: V23_JA,
  ru: V23_RU,
  ko: V23_KO,
  th: V23_TH,
};

export type FullDictionary = Dictionary &
  V3Dictionary &
  V4Dictionary &
  V5Dictionary &
  V6Dictionary &
  V7Dictionary &
  V9Dictionary &
  V10Dictionary &
  V11Dictionary &
  V12Dictionary &
  V13Dictionary &
  V14Dictionary &
  V15Dictionary &
  V16Dictionary &
  V17Dictionary &
  V18Dictionary &
  V19Dictionary &
  V20Dictionary &
  V21Dictionary &
  V22Dictionary &
  V23Dictionary;

const DICTIONARIES: Record<Language, Dictionary> = { en, vi, zh, ja, ru, ko, th };

export function getDict(lang: Language): FullDictionary {
  return {
    ...(DICTIONARIES[lang] ?? en),
    ...(V3_DICTIONARIES[lang] ?? V3_EN),
    ...(V4_DICTIONARIES[lang] ?? V4_EN),
    ...(V5_DICTIONARIES[lang] ?? V5_EN),
    ...(V6_DICTIONARIES[lang] ?? V6_EN),
    ...(V7_DICTIONARIES[lang] ?? V7_EN),
    ...(V9_DICTIONARIES[lang] ?? V9_EN),
    ...(V10_DICTIONARIES[lang] ?? V10_EN),
    ...(V11_DICTIONARIES[lang] ?? V11_EN),
    ...(V12_DICTIONARIES[lang] ?? V12_EN),
    ...(V13_DICTIONARIES[lang] ?? V13_EN),
    ...(V14_DICTIONARIES[lang] ?? V14_EN),
    ...(V15_DICTIONARIES[lang] ?? V15_EN),
    ...(V16_DICTIONARIES[lang] ?? V16_EN),
    ...(V17_DICTIONARIES[lang] ?? V17_EN),
    ...(V18_DICTIONARIES[lang] ?? V18_EN),
    ...(V19_DICTIONARIES[lang] ?? V19_EN),
    ...(V20_DICTIONARIES[lang] ?? V20_EN),
    ...(V21_DICTIONARIES[lang] ?? V21_EN),
    ...(V22_DICTIONARIES[lang] ?? V22_EN),
    ...(V23_DICTIONARIES[lang] ?? V23_EN),
  };
}

export function getLocale(lang: Language): string {
  return LANGUAGE_OPTIONS.find((o) => o.code === lang)?.locale ?? "en-US";
}
