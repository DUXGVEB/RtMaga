import { FLEX_CARD_DICTIONARIES, type FlexCardDictionary } from "./flexCard";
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

  // Home
  homeTitle: string;
  newChapters: string;
  continueReading: string;
  viewAllHistory: string;
  noRecentTitle: string;
  noRecentDesc: string;

  // Link input
  linkPlaceholder: string;
  fetching: string;
  open: string;
  openVerification: string;
  waitingVerification: string;
  toastOpeningVerify: string;
  toastVerifyDone: string;

  // Manga card & detail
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

  // Reader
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

  // History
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

  // Settings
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

  // Updates toasts
  toastFoundOne: (title: string, latest: string) => string;
  toastFoundMany: (n: number) => string;
  toastNoHistoryToCheck: string;
  toastNoNewChapters: (checked: number) => string;
  toastCheckFailed: string;

  // App release updates
  appUpdatesSection: string;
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

  // Errors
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

  // Reader modes (v2.0)
  readingModeLabel: string;
  readingModeDesc: string;
  modeVertical: string;
  modeHorizontal: string;
  verticalStyleLabel: string;
  verticalStyleDesc: string;
  verticalContinuous: string;
  verticalGrouped: string;
  horizontalDirLabel: string;
  dirLtr: string;
  dirRtl: string;
  pagesPerGroupLabel: string;
  pagesPerGroupDesc: string;
  pageGapLabel: (px: number) => string;
  groupGapLabel: (px: number) => string;
  snapModeLabel: string;
  snapNone: string;
  snapPage: string;
  snapGroup: string;
  groupSnapLabel: string;
  groupAlignLabel: string;
  alignCenter: string;
  alignStart: string;
  centerGroupsLabel: string;
  centerGroupsDesc: string;
  dimUnfocusedLabel: string;
  dimUnfocusedDesc: string;
  dimLevelLabel: (pct: number) => string;

  // In-app Proxy Mode (v2.0)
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

  // Serverless LAN Sync (v2.0)
  syncSection: string;
  syncSubtitle: string;
  syncDeviceLabel: (name: string) => string;
  syncPcSendTab: string;
  syncPcReceiveTab: string;
  syncPhoneReceiveTab: string;
  syncPhoneSendTab: string;
  syncStartQrBtn: string;
  syncStartPinBtn: string;
  syncCancelBtn: string;
  syncExpiresIn: (mmss: string) => string;
  syncWaitingPeer: string;
  syncCopyCode: string;
  syncCopied: string;
  syncFallbackAddr: (addr: string) => string;
  syncEnterPinLabel: string;
  syncEnterPinPlaceholder: string;
  syncManualAddrToggle: string;
  syncManualAddrPlaceholder: string;
  syncConnectBtn: string;
  syncConnecting: string;
  syncStartCamera: string;
  syncStopCamera: string;
  syncScanImageBtn: string;
  syncPasteCodePlaceholder: string;
  syncCameraError: string;
  syncQrNotFound: string;
  syncConfirmTitle: string;
  syncConfirmSendDesc: (peer: string, ip: string, count: number) => string;
  syncConfirmReceiveDesc: (peer: string, ip: string, count: number) => string;
  syncApproveBtn: string;
  syncDeclineBtn: string;
  syncWaitingOtherConfirm: string;
  syncTransferring: string;
  syncCompletedTitle: string;
  syncReportSummary: (added: number, updated: number, skipped: number, kept: number) => string;
  syncResetBtn: string;
  syncSecurityNote: string;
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

  homeTitle: "Paste a manga link to start reading",
  newChapters: "New Chapters",
  continueReading: "Continue Reading",
  viewAllHistory: "View all history",
  noRecentTitle: "No recent manga yet",
  noRecentDesc:
    "Paste any manga link above to start reading. Your reading progress will appear here automatically.",

  linkPlaceholder: "Paste manga/chapter URL or search by title...",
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
  chapterCount: (n) => `${n} chapters`,
  continueChapter: (name) => `Continue · ${name}`,
  startReading: "Start reading",
  readFromFirst: "Read from Chapter 1",
  chaptersHeading: "Chapters",
  filterChapters: "Filter chapters...",
  newestFirst: "Newest first",
  oldestFirst: "Oldest first",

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
  autoCheckLabel: "Auto-check manga in history",
  autoCheckDesc: "Runs in the background at your selected interval.",
  checkIntervalLabel: "Check interval",
  everyHours: (h) => (h === 1 ? "Every 1 hour" : `Every ${h} hours`),
  notificationsLabel: "Desktop notifications",
  notificationsDesc: "Show an OS notification when new chapters are found.",
  sourcesSection: "Sources",
  headlessLabel: "Background browser mode",
  headlessDesc: "Automatically used on Windows when a site loads page images via JavaScript.",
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

  readingModeLabel: "Reading mode",
  readingModeDesc: "Switch between vertical scrolling and horizontal page or spread scrolling.",
  modeVertical: "Vertical",
  modeHorizontal: "Horizontal",
  verticalStyleLabel: "Vertical layout",
  verticalStyleDesc: "Choose seamless continuous scrolling or grouped pages per view.",
  verticalContinuous: "Continuous strip",
  verticalGrouped: "Grouped pages",
  horizontalDirLabel: "Reading direction",
  dirLtr: "Left to Right (LTR)",
  dirRtl: "Right to Left (RTL)",
  pagesPerGroupLabel: "Pages per group",
  pagesPerGroupDesc: "Display 1, 2, 3, or a custom number of pages together (1-8).",
  pageGapLabel: (px) => `Spacing inside group (${px} px)`,
  groupGapLabel: (px) => `Spacing between groups (${px} px)`,
  snapModeLabel: "Snap behavior",
  snapNone: "Free",
  snapPage: "Page",
  snapGroup: "Group",
  groupSnapLabel: "Snap to group",
  groupAlignLabel: "Group alignment",
  alignCenter: "Center",
  alignStart: "Top / Start",
  centerGroupsLabel: "Center groups in viewport",
  centerGroupsDesc: "Center active page spreads horizontally in the viewport.",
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

  syncSection: "LAN Sync",
  syncSubtitle:
    "Direct device-to-device sync over local Wi-Fi or LAN. No central server or account required.",
  syncDeviceLabel: (name) => `This device: ${name}`,
  syncPcSendTab: "Send to Phone (QR)",
  syncPcReceiveTab: "Receive from Phone (Code)",
  syncPhoneReceiveTab: "Receive from PC (Scan QR)",
  syncPhoneSendTab: "Send to PC (Code)",
  syncStartQrBtn: "Generate QR Code",
  syncStartPinBtn: "Generate Pairing Code",
  syncCancelBtn: "End Session",
  syncExpiresIn: (mmss) => `Expires in ${mmss}`,
  syncWaitingPeer: "Waiting for the other device on the same LAN...",
  syncCopyCode: "Copy manual sync code",
  syncCopied: "Copied!",
  syncFallbackAddr: (addr) => `LAN address: ${addr}`,
  syncEnterPinLabel: "6-digit Pairing Code",
  syncEnterPinPlaceholder: "Enter 6-digit code",
  syncManualAddrToggle: "Auto-discovery blocked? Enter IP:Port manually",
  syncManualAddrPlaceholder: "e.g. 192.168.1.42:54321",
  syncConnectBtn: "Connect",
  syncConnecting: "Connecting...",
  syncStartCamera: "Scan QR with Camera",
  syncStopCamera: "Stop Camera",
  syncScanImageBtn: "Scan QR from Image",
  syncPasteCodePlaceholder: "Or paste manual sync code from PC...",
  syncCameraError: "Could not access camera. Use 'Scan QR from Image' or paste the manual sync code.",
  syncQrNotFound: "No valid RtMaga QR code found in the selected image.",
  syncConfirmTitle: "Confirm Data Transfer",
  syncConfirmSendDesc: (peer, ip, count) =>
    `Send ${count} manga entries and reading progress to "${peer}" (${ip})?`,
  syncConfirmReceiveDesc: (peer, ip, count) =>
    `Receive and merge ${count} manga entries from "${peer}" (${ip})? Newer chapters win automatically.`,
  syncApproveBtn: "Confirm & Sync",
  syncDeclineBtn: "Decline",
  syncWaitingOtherConfirm: "Waiting for the other device to confirm...",
  syncTransferring: "Transferring & merging reading history...",
  syncCompletedTitle: "Sync Completed",
  syncReportSummary: (added, updated, skipped, kept) =>
    `Added ${added} new • Updated ${updated} chapters • Skipped ${skipped} unchanged • Kept ${kept} newer on this device`,
  syncResetBtn: "Done",
  syncSecurityNote:
    "One-time session expires in 5 min • Max 5 failed attempts • Same LAN only • Data sync only, no remote control.",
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

  homeTitle: "Dán liên kết truyện để đọc ngay",
  newChapters: "Có chương mới",
  continueReading: "Đọc tiếp",
  viewAllHistory: "Xem tất cả lịch sử",
  noRecentTitle: "Chưa có truyện nào gần đây",
  noRecentDesc:
    "Dán một liên kết truyện vào ô phía trên để bắt đầu. Tiến độ đọc sẽ tự động lưu tại đây.",

  linkPlaceholder: "Dán liên kết truyện/chương hoặc nhập tên để tìm...",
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
  newestFirst: "Mới nhất trước",
  oldestFirst: "Cũ nhất trước",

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
  autoCheckLabel: "Tự động kiểm tra truyện trong lịch sử",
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

  readingModeLabel: "Chế độ đọc",
  readingModeDesc: "Chuyển đổi giữa cuộn dọc và cuộn ngang theo trang hoặc nhóm trang.",
  modeVertical: "Cuộn dọc",
  modeHorizontal: "Cuộn ngang",
  verticalStyleLabel: "Kiểu cuộn dọc",
  verticalStyleDesc: "Chọn cuộn liên tục liền mạch hoặc gom nhiều trang thành từng nhóm.",
  verticalContinuous: "Cuộn liên tục",
  verticalGrouped: "Gom nhóm trang",
  horizontalDirLabel: "Hướng đọc ngang",
  dirLtr: "Trái sang phải",
  dirRtl: "Phải sang trái",
  pagesPerGroupLabel: "Số trang mỗi nhóm",
  pagesPerGroupDesc: "Hiển thị 1, 2, 3 hoặc số trang tùy chỉnh trong mỗi nhóm (1–8).",
  pageGapLabel: (px) => `Khoảng cách trong nhóm (${px} px)`,
  groupGapLabel: (px) => `Khoảng cách giữa các nhóm (${px} px)`,
  snapModeLabel: "Chế độ căn dừng",
  snapNone: "Tự do",
  snapPage: "Theo trang",
  snapGroup: "Theo nhóm",
  groupSnapLabel: "Tự căn dừng theo nhóm",
  groupAlignLabel: "Căn lề nhóm trang",
  alignCenter: "Giữa khung",
  alignStart: "Đầu khung",
  centerGroupsLabel: "Căn giữa nhóm trang",
  centerGroupsDesc: "Căn giữa nhóm trang đang đọc theo chiều ngang màn hình.",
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

  syncSection: "Đồng bộ qua mạng LAN",
  syncSubtitle:
    "Truyền lịch sử đọc trực tiếp giữa các thiết bị cùng mạng Wi-Fi hoặc LAN. Không cần máy chủ trung tâm hay tài khoản.",
  syncDeviceLabel: (name) => `Thiết bị này: ${name}`,
  syncPcSendTab: "Gửi sang điện thoại (QR)",
  syncPcReceiveTab: "Nhận từ điện thoại (Mã ghép nối)",
  syncPhoneReceiveTab: "Nhận từ máy tính (Quét QR)",
  syncPhoneSendTab: "Gửi sang máy tính (Mã ghép nối)",
  syncStartQrBtn: "Tạo mã QR đồng bộ",
  syncStartPinBtn: "Tạo mã ghép nối 6 số",
  syncCancelBtn: "Kết thúc phiên",
  syncExpiresIn: (mmss) => `Hết hạn sau ${mmss}`,
  syncWaitingPeer: "Đang chờ thiết bị kia kết nối trong cùng mạng LAN...",
  syncCopyCode: "Sao chép mã dự phòng",
  syncCopied: "Đã sao chép!",
  syncFallbackAddr: (addr) => `Địa chỉ LAN: ${addr}`,
  syncEnterPinLabel: "Mã ghép nối 6 chữ số",
  syncEnterPinPlaceholder: "Nhập mã 6 số",
  syncManualAddrToggle: "Không tự tìm thấy? Nhập địa chỉ IP:Cổng thủ công",
  syncManualAddrPlaceholder: "vd: 192.168.1.42:54321",
  syncConnectBtn: "Kết nối",
  syncConnecting: "Đang kết nối...",
  syncStartCamera: "Quét QR bằng máy ảnh",
  syncStopCamera: "Tắt máy ảnh",
  syncScanImageBtn: "Quét QR từ ảnh",
  syncPasteCodePlaceholder: "Hoặc dán mã dự phòng từ máy tính...",
  syncCameraError:
    "Không thể truy cập máy ảnh. Vui lòng dùng 'Quét QR từ ảnh' hoặc dán mã dự phòng.",
  syncQrNotFound: "Không tìm thấy mã QR RtMaga hợp lệ trong ảnh đã chọn.",
  syncConfirmTitle: "Xác nhận truyền dữ liệu",
  syncConfirmSendDesc: (peer, ip, count) =>
    `Gửi ${count} truyện và tiến độ đọc sang "${peer}" (${ip})?`,
  syncConfirmReceiveDesc: (peer, ip, count) =>
    `Nhận và gộp ${count} truyện từ "${peer}" (${ip})? Truyện trùng sẽ giữ chương đọc mới hơn.`,
  syncApproveBtn: "Xác nhận & Đồng bộ",
  syncDeclineBtn: "Từ chối",
  syncWaitingOtherConfirm: "Đang chờ thiết bị kia xác nhận...",
  syncTransferring: "Đang truyền và gộp lịch sử đọc...",
  syncCompletedTitle: "Đồng bộ hoàn tất",
  syncReportSummary: (added, updated, skipped, kept) =>
    `Thêm mới ${added} • Cập nhật ${updated} chương mới hơn • Bỏ qua ${skipped} chương không đổi • Giữ ${kept} bản mới hơn trên thiết bị này`,
  syncResetBtn: "Hoàn tất",
  syncSecurityNote:
    "Phiên dùng một lần, tự hủy sau 5 phút • Tối đa 5 lần nhập sai • Chỉ hoạt động trong cùng mạng LAN • Chỉ đồng bộ dữ liệu, không điều khiển thiết bị.",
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

  homeTitle: "粘贴漫画链接即可开始阅读",
  newChapters: "有新章节",
  continueReading: "继续阅读",
  viewAllHistory: "查看全部历史",
  noRecentTitle: "暂无阅读记录",
  noRecentDesc: "在上方粘贴漫画链接开始阅读，您的进度会自动保存在这里。",

  linkPlaceholder: "粘贴漫画或章节链接",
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
  autoCheckLabel: "自动检查历史漫画更新",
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

  readingModeLabel: "阅读模式",
  readingModeDesc: "在竖向滚动与横向分页/分组滚动之间切换。",
  modeVertical: "竖向滚动",
  modeHorizontal: "横向滚动",
  verticalStyleLabel: "竖向排版",
  verticalStyleDesc: "选择无缝连续长图滚动或按页分组显示。",
  verticalContinuous: "连续长图",
  verticalGrouped: "分组页面",
  horizontalDirLabel: "翻页方向",
  dirLtr: "从左到右 (LTR)",
  dirRtl: "从右到左 (RTL)",
  pagesPerGroupLabel: "每组页数",
  pagesPerGroupDesc: "每组同时显示 1、2、3 或自定义页数 (1-8)。",
  pageGapLabel: (px) => `组内页距 (${px} px)`,
  groupGapLabel: (px) => `组间距离 (${px} px)`,
  snapModeLabel: "吸附对齐",
  snapNone: "自由",
  snapPage: "按页",
  snapGroup: "按组",
  groupSnapLabel: "按组吸附对齐",
  groupAlignLabel: "分组对齐方式",
  alignCenter: "居中",
  alignStart: "靠前/顶部",
  centerGroupsLabel: "页面组水平居中",
  centerGroupsDesc: "在视口中水平居中当前显示的页面组。",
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

  syncSection: "局域网同步（无服务器）",
  syncSubtitle: "在同一 Wi-Fi/局域网内设备间直连同步，无需后端或账号。",
  syncDeviceLabel: (name) => `当前设备：${name}`,
  syncPcSendTab: "发送到手机（二维码）",
  syncPcReceiveTab: "从手机接收（配对码）",
  syncPhoneReceiveTab: "从电脑接收（扫码）",
  syncPhoneSendTab: "发送到电脑（配对码）",
  syncStartQrBtn: "生成同步二维码",
  syncStartPinBtn: "生成 6 位配对码",
  syncCancelBtn: "结束会话",
  syncExpiresIn: (mmss) => `${mmss} 后过期`,
  syncWaitingPeer: "正在等待同一局域网内的另一台设备连接...",
  syncCopyCode: "复制备用码",
  syncCopied: "已复制！",
  syncFallbackAddr: (addr) => `局域网地址：${addr}`,
  syncEnterPinLabel: "6 位配对码",
  syncEnterPinPlaceholder: "输入 6 位配对码",
  syncManualAddrToggle: "无法自动发现？手动输入 IP:端口",
  syncManualAddrPlaceholder: "例：192.168.1.42:54321",
  syncConnectBtn: "连接",
  syncConnecting: "连接中...",
  syncStartCamera: "使用相机扫码",
  syncStopCamera: "关闭相机",
  syncScanImageBtn: "从相册图片扫码",
  syncPasteCodePlaceholder: "或粘贴来自电脑的备用同步码...",
  syncCameraError: "无法访问相机，请使用“从相册图片扫码”或粘贴备用码。",
  syncQrNotFound: "所选图片中未识别到有效的 RtMaga 二维码。",
  syncConfirmTitle: "确认数据传输",
  syncConfirmSendDesc: (peer, ip, count) =>
    `确定将 ${count} 部漫画的阅读记录发送到 "${peer}" (${ip}) 吗？`,
  syncConfirmReceiveDesc: (peer, ip, count) =>
    `确定接收并合并来自 "${peer}" (${ip}) 的 ${count} 部漫画记录吗？重复漫画会自动保留进度更新的章节。`,
  syncApproveBtn: "确认并同步",
  syncDeclineBtn: "拒绝",
  syncWaitingOtherConfirm: "正在等待对方设备确认...",
  syncTransferring: "正在传输并合并阅读历史...",
  syncCompletedTitle: "同步完成",
  syncReportSummary: (added, updated, skipped, kept) =>
    `新增 ${added} • 更新 ${updated} 个新章节 • 跳过 ${skipped} 个相同章节 • 保留本地较新 ${kept} 部`,
  syncResetBtn: "完成",
  syncSecurityNote:
    "一次性会话 5 分钟后自动销毁 • 最多允许 5 次错误 • 仅限同局域网 • 仅同步数据，无远程控制权限。",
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

  homeTitle: "マンガのリンクを貼ってすぐ読む",
  newChapters: "新着チャプター",
  continueReading: "続きを読む",
  viewAllHistory: "履歴をすべて見る",
  noRecentTitle: "最近読んだ作品はありません",
  noRecentDesc: "上の入力欄にリンクを貼ると読み始められ、進捗がここに保存されます。",

  linkPlaceholder: "作品またはチャプターの URL を貼り付け",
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
  autoCheckLabel: "履歴の作品を自動確認",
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

  readingModeLabel: "閲覧モード",
  readingModeDesc: "縦スクロールと横スクロール（見開き/グループ表示）を切り替えます。",
  modeVertical: "縦スクロール",
  modeHorizontal: "横スクロール",
  verticalStyleLabel: "縦レイアウト",
  verticalStyleDesc: "連続スクロールまたは複数ページをまとめたグループ表示を選択します。",
  verticalContinuous: "連続表示",
  verticalGrouped: "グループ表示",
  horizontalDirLabel: "読む方向",
  dirLtr: "左から右 (LTR)",
  dirRtl: "右から左 (RTL)",
  pagesPerGroupLabel: "1グループあたりのページ数",
  pagesPerGroupDesc: "1、2、3 ページまたはカスタム数 (1-8) をまとめて表示します。",
  pageGapLabel: (px) => `グループ内の間隔 (${px} px)`,
  groupGapLabel: (px) => `グループ間の間隔 (${px} px)`,
  snapModeLabel: "スナップ動作",
  snapNone: "自由",
  snapPage: "ページ",
  snapGroup: "グループ",
  groupSnapLabel: "グループ単位でスナップ",
  groupAlignLabel: "グループ配置",
  alignCenter: "中央",
  alignStart: "先頭",
  centerGroupsLabel: "グループを中央揃え",
  centerGroupsDesc: "現在のページグループを画面中央に配置します。",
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

  syncSection: "LAN 同期（サーバーレス）",
  syncSubtitle: "同じ Wi-Fi/LAN 内の端末同士で直接同期。外部サーバーやアカウント不要。",
  syncDeviceLabel: (name) => `この端末: ${name}`,
  syncPcSendTab: "スマホへ送信 (QR)",
  syncPcReceiveTab: "スマホから受信 (コード)",
  syncPhoneReceiveTab: "PC から受信 (QR スキャン)",
  syncPhoneSendTab: "PC へ送信 (コード)",
  syncStartQrBtn: "QR コードを生成",
  syncStartPinBtn: "6 桁のペアリングコードを生成",
  syncCancelBtn: "セッション終了",
  syncExpiresIn: (mmss) => `残り ${mmss}`,
  syncWaitingPeer: "同じ LAN 内の相手端末を待機中...",
  syncCopyCode: "予備コードをコピー",
  syncCopied: "コピーしました！",
  syncFallbackAddr: (addr) => `LAN アドレス: ${addr}`,
  syncEnterPinLabel: "6 桁のペアリングコード",
  syncEnterPinPlaceholder: "6 桁のコードを入力",
  syncManualAddrToggle: "自動検出できない場合は IP:ポートを手動入力",
  syncManualAddrPlaceholder: "例: 192.168.1.42:54321",
  syncConnectBtn: "接続",
  syncConnecting: "接続中...",
  syncStartCamera: "カメラで QR をスキャン",
  syncStopCamera: "カメラ停止",
  syncScanImageBtn: "画像から QR を読み取る",
  syncPasteCodePlaceholder: "または PC の予備コードを貼り付け...",
  syncCameraError:
    "カメラにアクセスできません。「画像から QR を読み取る」か予備コードを使用してください。",
  syncQrNotFound: "選択した画像から有効な RtMaga QR コードが見つかりませんでした。",
  syncConfirmTitle: "データ転送の確認",
  syncConfirmSendDesc: (peer, ip, count) =>
    `${count} 作品の閲覧履歴を "${peer}" (${ip}) へ送信しますか？`,
  syncConfirmReceiveDesc: (peer, ip, count) =>
    `"${peer}" (${ip}) から ${count} 作品の履歴を受信して統合しますか？より進んだ話が優先されます。`,
  syncApproveBtn: "確認して同期",
  syncDeclineBtn: "拒否",
  syncWaitingOtherConfirm: "相手端末の確認を待っています...",
  syncTransferring: "履歴を転送・統合しています...",
  syncCompletedTitle: "同期完了",
  syncReportSummary: (added, updated, skipped, kept) =>
    `新規 ${added} • 更新 ${updated} • 同一スキップ ${skipped} • ローカル優先 ${kept}`,
  syncResetBtn: "完了",
  syncSecurityNote:
    "ワンタイムコードは 5 分で失効 • 最大 5 回まで再試行可 • 同一 LAN 限定 • 同期データ専用（遠隔操作不可）。",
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

  homeTitle: "Вставьте ссылку на мангу, чтобы начать читать",
  newChapters: "Новые главы",
  continueReading: "Продолжить чтение",
  viewAllHistory: "Вся история",
  noRecentTitle: "Недавней манги пока нет",
  noRecentDesc:
    "Вставьте ссылку выше, чтобы начать. Прогресс чтения будет сохраняться здесь автоматически.",

  linkPlaceholder: "Вставьте ссылку на мангу или главу",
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
  autoCheckLabel: "Автопроверка манги из истории",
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

  readingModeLabel: "Режим чтения",
  readingModeDesc: "Переключение между вертикальной и горизонтальной прокруткой.",
  modeVertical: "Вертикальный",
  modeHorizontal: "Горизонтальный",
  verticalStyleLabel: "Вертикальная раскладка",
  verticalStyleDesc: "Бесшовная лента или группировка нескольких страниц.",
  verticalContinuous: "Непрерывная лента",
  verticalGrouped: "Группы страниц",
  horizontalDirLabel: "Направление чтения",
  dirLtr: "Слева направо (LTR)",
  dirRtl: "Справа налево (RTL)",
  pagesPerGroupLabel: "Страниц в группе",
  pagesPerGroupDesc: "Отображение 1, 2, 3 или произвольного числа страниц вместе (1-8).",
  pageGapLabel: (px) => `Отступ внутри группы (${px} px)`,
  groupGapLabel: (px) => `Отступ между группами (${px} px)`,
  snapModeLabel: "Привязка (Snap)",
  snapNone: "Свободно",
  snapPage: "Страница",
  snapGroup: "Группа",
  groupSnapLabel: "Привязка к группам",
  groupAlignLabel: "Выравнивание групп",
  alignCenter: "По центру",
  alignStart: "По верху / началу",
  centerGroupsLabel: "Центрировать группы",
  centerGroupsDesc: "Центрировать активную группу страниц по горизонтали.",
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

  syncSection: "LAN-синхронизация (без сервера)",
  syncSubtitle: "Прямой обмен историей по локальной сети Wi-Fi/LAN. Без облака и аккаунтов.",
  syncDeviceLabel: (name) => `Это устройство: ${name}`,
  syncPcSendTab: "Отправить на телефон (QR)",
  syncPcReceiveTab: "Получить с телефона (Код)",
  syncPhoneReceiveTab: "Получить с ПК (QR)",
  syncPhoneSendTab: "Отправить на ПК (Код)",
  syncStartQrBtn: "Создать QR-код",
  syncStartPinBtn: "Создать 6-значный код",
  syncCancelBtn: "Завершить сессию",
  syncExpiresIn: (mmss) => `Истекает через ${mmss}`,
  syncWaitingPeer: "Ожидание другого устройства в той же сети LAN...",
  syncCopyCode: "Скопировать резервный код",
  syncCopied: "Скопировано!",
  syncFallbackAddr: (addr) => `Адрес LAN: ${addr}`,
  syncEnterPinLabel: "6-значный код сопряжения",
  syncEnterPinPlaceholder: "Введите 6 цифр",
  syncManualAddrToggle: "Не найдено автоматически? Ввести IP:Port вручную",
  syncManualAddrPlaceholder: "напр. 192.168.1.42:54321",
  syncConnectBtn: "Подключить",
  syncConnecting: "Подключение...",
  syncStartCamera: "Сканировать QR камерой",
  syncStopCamera: "Остановить камеру",
  syncScanImageBtn: "Сканировать QR с фото",
  syncPasteCodePlaceholder: "Или вставьте резервный код с ПК...",
  syncCameraError:
    "Нет доступа к камере. Выберите «Сканировать QR с фото» или вставьте резервный код.",
  syncQrNotFound: "На выбранном изображении не найден действительный QR-код RtMaga.",
  syncConfirmTitle: "Подтвердите передачу данных",
  syncConfirmSendDesc: (peer, ip, count) =>
    `Отправить ${count} записей истории чтения на «${peer}» (${ip})?`,
  syncConfirmReceiveDesc: (peer, ip, count) =>
    `Принять и объединить ${count} записей от «${peer}» (${ip})? Сохраняются более новые главы.`,
  syncApproveBtn: "Подтвердить и синхронизировать",
  syncDeclineBtn: "Отклонить",
  syncWaitingOtherConfirm: "Ожидание подтверждения на другом устройстве...",
  syncTransferring: "Передача и объединение истории чтения...",
  syncCompletedTitle: "Синхронизация завершена",
  syncReportSummary: (added, updated, skipped, kept) =>
    `Добавлено ${added} • Обновлено ${updated} • Пропущено ${skipped} • Локально новее ${kept}`,
  syncResetBtn: "Готово",
  syncSecurityNote:
    "Одноразовая сессия истекает через 5 мин • Макс. 5 попыток • Только одна сеть LAN • Только данные чтения.",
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

  homeTitle: "만화 링크를 붙여넣어 바로 읽기",
  newChapters: "새 챕터",
  continueReading: "이어서 읽기",
  viewAllHistory: "전체 기록 보기",
  noRecentTitle: "최근 읽은 만화가 없습니다",
  noRecentDesc: "위에 만화 링크를 붙여넣어 시작하세요. 읽기 진행 상황이 자동으로 저장됩니다.",

  linkPlaceholder: "만화 또는 챕터 URL 붙여넣기",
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
  autoCheckLabel: "기록의 만화 자동 확인",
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

  readingModeLabel: "읽기 모드",
  readingModeDesc: "세로 스크롤과 가로 페이지/그룹 스크롤을 전환합니다.",
  modeVertical: "세로 스크롤",
  modeHorizontal: "가로 스크롤",
  verticalStyleLabel: "세로 레이아웃",
  verticalStyleDesc: "연속 스크롤 또는 여러 페이지를 묶어 보는 그룹 표시를 선택합니다.",
  verticalContinuous: "연속 스크롤",
  verticalGrouped: "페이지 그룹",
  horizontalDirLabel: "읽기 방향",
  dirLtr: "왼쪽에서 오른쪽 (LTR)",
  dirRtl: "오른쪽에서 왼쪽 (RTL)",
  pagesPerGroupLabel: "그룹당 페이지 수",
  pagesPerGroupDesc: "1, 2, 3 또는 사용자 지정 개수(1-8)의 페이지를 함께 표시합니다.",
  pageGapLabel: (px) => `그룹 내 간격 (${px} px)`,
  groupGapLabel: (px) => `그룹 간 간격 (${px} px)`,
  snapModeLabel: "스냅 동작",
  snapNone: "자유",
  snapPage: "페이지",
  snapGroup: "그룹",
  groupSnapLabel: "그룹 단위 스냅",
  groupAlignLabel: "그룹 정렬",
  alignCenter: "가운데",
  alignStart: "상단 / 시작",
  centerGroupsLabel: "뷰포트 가운데 정렬",
  centerGroupsDesc: "현재 페이지 그룹을 화면 가로 중앙에 배치합니다.",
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

  syncSection: "LAN 동기화 (서버 없음)",
  syncSubtitle: "같은 Wi-Fi/LAN 내 기기끼리 직접 동기화합니다. 백엔드나 계정이 필요 없습니다.",
  syncDeviceLabel: (name) => `이 기기: ${name}`,
  syncPcSendTab: "휴대폰으로 보내기 (QR)",
  syncPcReceiveTab: "휴대폰에서 받기 (코드)",
  syncPhoneReceiveTab: "PC에서 받기 (QR 스캔)",
  syncPhoneSendTab: "PC로 보내기 (코드)",
  syncStartQrBtn: "QR 코드 생성",
  syncStartPinBtn: "6자리 페어링 코드 생성",
  syncCancelBtn: "세션 종료",
  syncExpiresIn: (mmss) => `${mmss} 후 만료`,
  syncWaitingPeer: "같은 LAN의 상대 기기를 기다리는 중...",
  syncCopyCode: "대체 코드 복사",
  syncCopied: "복사됨!",
  syncFallbackAddr: (addr) => `LAN 주소: ${addr}`,
  syncEnterPinLabel: "6자리 페어링 코드",
  syncEnterPinPlaceholder: "6자리 코드 입력",
  syncManualAddrToggle: "자동 검색이 안 되나요? IP:포트 직접 입력",
  syncManualAddrPlaceholder: "예: 192.168.1.42:54321",
  syncConnectBtn: "연결",
  syncConnecting: "연결 중...",
  syncStartCamera: "카메라로 QR 스캔",
  syncStopCamera: "카메라 중지",
  syncScanImageBtn: "이미지에서 QR 스캔",
  syncPasteCodePlaceholder: "또는 PC의 대체 코드를 붙여넣기...",
  syncCameraError:
    "카메라에 접근할 수 없습니다. '이미지에서 QR 스캔' 또는 대체 코드를 사용하세요.",
  syncQrNotFound: "선택한 이미지에서 유효한 RtMaga QR 코드를 찾을 수 없습니다.",
  syncConfirmTitle: "데이터 전송 확인",
  syncConfirmSendDesc: (peer, ip, count) =>
    `${count}개의 만화 기록을 "${peer}" (${ip})로 보낼까요?`,
  syncConfirmReceiveDesc: (peer, ip, count) =>
    `"${peer}" (${ip})에서 ${count}개의 만화 기록을 받아 병합할까요? 더 최신 챕터가 자동 유지됩니다.`,
  syncApproveBtn: "확인 및 동기화",
  syncDeclineBtn: "거절",
  syncWaitingOtherConfirm: "상대 기기의 확인을 기다리는 중...",
  syncTransferring: "읽기 기록을 전송하고 병합하는 중...",
  syncCompletedTitle: "동기화 완료",
  syncReportSummary: (added, updated, skipped, kept) =>
    `신규 ${added} • 최신화 ${updated} • 동일 건너뜀 ${skipped} • 로컬 유지 ${kept}`,
  syncResetBtn: "완료",
  syncSecurityNote:
    "일회용 세션 5분 만료 • 최대 5회 실패 제한 • 동일 LAN 전용 • 데이터 동기화 전용(원격 제어 불가).",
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

  homeTitle: "วางลิงก์มังงะเพื่อเริ่มอ่านทันที",
  newChapters: "มีตอนใหม่",
  continueReading: "อ่านต่อ",
  viewAllHistory: "ดูประวัติทั้งหมด",
  noRecentTitle: "ยังไม่มีประวัติการอ่าน",
  noRecentDesc: "วางลิงก์มังงะด้านบนเพื่อเริ่มอ่าน ความคืบหน้าจะถูกบันทึกไว้ที่นี่อัตโนมัติ",

  linkPlaceholder: "วางลิงก์มังงะหรือลิงก์ตอน",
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
  autoCheckLabel: "เช็กมังงะในประวัติอัตโนมัติ",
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

  readingModeLabel: "โหมดการอ่าน",
  readingModeDesc: "สลับระหว่างการเลื่อนแนวตั้งและการเลื่อนแนวนอนแบบหน้าเดียวหรือกลุ่มหน้า",
  modeVertical: "แนวตั้ง",
  modeHorizontal: "แนวนอน",
  verticalStyleLabel: "รูปแบบแนวตั้ง",
  verticalStyleDesc: "เลือกเลื่อนต่อเนื่องแบบไร้รอยต่อหรือจัดกลุ่มหน้าต่อมุมมอง",
  verticalContinuous: "เลื่อนต่อเนื่อง",
  verticalGrouped: "จัดกลุ่มหน้า",
  horizontalDirLabel: "ทิศทางการอ่าน",
  dirLtr: "ซ้ายไปขวา (LTR)",
  dirRtl: "ขวาไปซ้าย (RTL)",
  pagesPerGroupLabel: "จำนวนหน้าต่อกลุ่ม",
  pagesPerGroupDesc: "แสดง 1, 2, 3 หรือกำหนดจำนวนหน้าเองพร้อมกัน (1-8)",
  pageGapLabel: (px) => `ระยะห่างภายในกลุ่ม (${px} px)`,
  groupGapLabel: (px) => `ระยะห่างระหว่างกลุ่ม (${px} px)`,
  snapModeLabel: "การล็อกตำแหน่ง (Snap)",
  snapNone: "อิสระ",
  snapPage: "ทีละหน้า",
  snapGroup: "ทีละกลุ่ม",
  groupSnapLabel: "ล็อกตำแหน่งตามกลุ่ม",
  groupAlignLabel: "การจัดวางกลุ่ม",
  alignCenter: "กึ่งกลาง",
  alignStart: "ด้านบน / จุดเริ่มต้น",
  centerGroupsLabel: "จัดกลุ่มให้อยู่กึ่งกลางจอ",
  centerGroupsDesc: "จัดกลุ่มหน้าที่กำลังอ่านให้อยู่กึ่งกลางแนวนอน",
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

  syncSection: "ซิงค์ผ่าน LAN (ไม่ใช้เซิร์ฟเวอร์)",
  syncSubtitle: "ซิงค์ประวัติการอ่านโดยตรงระหว่างอุปกรณ์ใน Wi-Fi/LAN เดียวกัน ไม่มีแบ็กเอนด์หรือบัญชี",
  syncDeviceLabel: (name) => `อุปกรณ์นี้: ${name}`,
  syncPcSendTab: "ส่งไปยังมือถือ (QR)",
  syncPcReceiveTab: "รับจากมือถือ (รหัสจับคู่)",
  syncPhoneReceiveTab: "รับจากคอมพิวเตอร์ (สแกน QR)",
  syncPhoneSendTab: "ส่งไปยังคอมพิวเตอร์ (รหัสจับคู่)",
  syncStartQrBtn: "สร้างคิวอาร์โค้ด",
  syncStartPinBtn: "สร้างรหัสจับคู่ 6 หลัก",
  syncCancelBtn: "สิ้นสุดเซสชัน",
  syncExpiresIn: (mmss) => `หมดอายุใน ${mmss}`,
  syncWaitingPeer: "กำลังรออุปกรณ์อีกเครื่องในเครือข่าย LAN เดียวกัน...",
  syncCopyCode: "คัดลอกรหัสสำรอง",
  syncCopied: "คัดลอกแล้ว!",
  syncFallbackAddr: (addr) => `ที่อยู่ LAN: ${addr}`,
  syncEnterPinLabel: "รหัสจับคู่ 6 หลัก",
  syncEnterPinPlaceholder: "กรอกรหัส 6 หลัก",
  syncManualAddrToggle: "ค้นหาอัตโนมัติไม่พบ? กรอก IP:Port ด้วยตนเอง",
  syncManualAddrPlaceholder: "เช่น 192.168.1.42:54321",
  syncConnectBtn: "เชื่อมต่อ",
  syncConnecting: "กำลังเชื่อมต่อ...",
  syncStartCamera: "สแกน QR ด้วยกล้อง",
  syncStopCamera: "ปิดกล้อง",
  syncScanImageBtn: "สแกน QR จากรูปภาพ",
  syncPasteCodePlaceholder: "หรือวางรหัสสำรองจากคอมพิวเตอร์...",
  syncCameraError: "ไม่สามารถเข้าถึงกล้องได้ ใช้ 'สแกน QR จากรูปภาพ' หรือวางรหัสสำรองแทน",
  syncQrNotFound: "ไม่พบคิวอาร์โค้ด RtMaga ที่ถูกต้องในรูปภาพที่เลือก",
  syncConfirmTitle: "ยืนยันการโอนถ่ายข้อมูล",
  syncConfirmSendDesc: (peer, ip, count) =>
    `ส่งประวัติมังงะ ${count} เรื่องไปยัง "${peer}" (${ip}) หรือไม่?`,
  syncConfirmReceiveDesc: (peer, ip, count) =>
    `รับและรวมมังงะ ${count} เรื่องจาก "${peer}" (${ip}) หรือไม่? เรื่องที่ซ้ำจะเก็บตอนที่อ่านไกลกว่า`,
  syncApproveBtn: "ยืนยันและซิงค์",
  syncDeclineBtn: "ปฏิเสธ",
  syncWaitingOtherConfirm: "กำลังรอให้อีกอุปกรณ์กดยืนยัน...",
  syncTransferring: "กำลังโอนถ่ายและรวมประวัติการอ่าน...",
  syncCompletedTitle: "ซิงค์เสร็จสมบูรณ์",
  syncReportSummary: (added, updated, skipped, kept) =>
    `เพิ่มใหม่ ${added} • อัปเดตตอนใหม่ ${updated} • ข้ามตอนเดิม ${skipped} • เก็บของเครื่องนี้ ${kept}`,
  syncResetBtn: "เสร็จสิ้น",
  syncSecurityNote:
    "รหัสใช้ครั้งเดียวหมดอายุใน 5 นาที • ผิดได้สูงสุด 5 ครั้ง • เฉพาะ LAN เดียวกัน • ซิงค์ข้อมูลเท่านั้น ไม่ควบคุมอุปกรณ์",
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
  tapZonesLabel: string;
  tapZonesDesc: string;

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
  bookmarksSubtitle: "Your saved manga — prioritized first when checking for new chapters and included in LAN Sync.",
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
  tapZonesLabel: "Horizontal edge tap zones",
  tapZonesDesc: "Tap left/right edges to turn pages and tap center to toggle controls in horizontal mode.",

  deviceIdentitySection: "Device Identity",
  deviceDetectedLabel: "Detected device",
  deviceCustomNameLabel: "Display name (LAN Sync)",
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
  bookmarksSubtitle: "Danh sách yêu thích — được ưu tiên kiểm tra chương mới trước và tự động đồng bộ qua LAN.",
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
  tapZonesLabel: "Chạm cạnh trái/phải để chuyển trang",
  tapZonesDesc: "Trong chế độ đọc ngang: chạm cạnh trái/phải để sang trang, chạm giữa để ẩn/hiện thanh công cụ.",

  deviceIdentitySection: "Tên thiết bị",
  deviceDetectedLabel: "Thiết bị được nhận diện",
  deviceCustomNameLabel: "Tên hiển thị (Đồng bộ LAN)",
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
  bookmarksSubtitle: "优先检查新章节并自动包含在局域网同步中。",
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
  tapZonesLabel: "横向边缘点击翻页",
  tapZonesDesc: "在横向模式中点击左右边缘翻页，点击中间切换工具栏。",
  deviceIdentitySection: "设备名称",
  deviceDetectedLabel: "检测到的设备",
  deviceCustomNameLabel: "自定义名称 (局域网同步)",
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
  bookmarksSubtitle: "新着チェックで優先され、LAN同期にも含まれます。",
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
  deviceCustomNameLabel: "表示名 (LAN同期)",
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
  bookmarksSubtitle: "Проверяются первыми на новые главы и синхронизируются по LAN.",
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
  bookmarksSubtitle: "새 챕터 확인 시 우선 체크되며 LAN 동기화에도 포함됩니다.",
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
  bookmarksSubtitle: "ตรวจสอบตอนใหม่ก่อนเป็นอันดับแรกและซิงค์ผ่าน LAN โดยอัตโนมัติ",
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
  // Granular errors
  errUnsupportedSourceTitle: (host: string) => string;
  errTimeoutTitle: string;
  errHttpStatusTitle: (status: number) => string;
  errMissingImagesTitle: string;
  errInvalidImageTitle: string;
  errCorruptedDataTitle: string;

  // Settings reset toasts
  toastSectionReset: string;
  toastAllSettingsReset: string;

  // PageImage & Reader v2.2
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

  // Library, cards & Completed section
  badgeCompleted: string;
  unreadBadge: (n: number) => string;
  coverTapResumeHint: string;
  toastMangaCompletedNoResume: string;
  crashRecoveryTitle: string;
  crashRecoveryDesc: (title: string, chapter: string) => string;
  crashRecoveryResume: string;
  completedSection: string;
  completedSectionDesc: string;

  // Manga detail (Quick jump, Hide, Permanent Delete)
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

  // Visual Preview
  visualPreviewTitle: string;
  previewGapChip: string;
  previewMarginChip: string;

  // Diagnostics Panel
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

  // Searchable Settings, Behavior, Speed Limit, Scoped Cache, Hidden Manga, Reset All
  settingsSearchPlaceholder: string;
  settingsSearchClear: string;
  settingsSearchEmpty: (query: string) => string;
  resetSectionBtn: string;
  verticalMarginLabel: (px: number) => string;
  verticalMarginDesc: string;
  dimLevelDesc: string;
  horizontalDirDesc: string;
  pageGapDesc: string;
  groupGapDesc: string;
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

  // Second-pass polish: DNS disabled banner, collapsible reader categories, floating long-press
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

  settingsSearchPlaceholder: "Search settings (e.g. speed, cache, gap, double tap, hidden, logs)...",
  settingsSearchClear: "Clear search",
  settingsSearchEmpty: (q) => `No settings match "${q}".`,
  resetSectionBtn: "Reset",
  verticalMarginLabel: (px) => `Vertical side margin (${px} px)`,
  verticalMarginDesc: "Add breathing room on the left and right edges in vertical reading mode.",
  dimLevelDesc: "Adjust how strongly non-focused pages are dimmed.",
  horizontalDirDesc: "Choose Western (LTR) or Japanese manga (RTL) page progression.",
  pageGapDesc: "Spacing between individual pages inside a spread group.",
  groupGapDesc: "Spacing separating consecutive page groups in horizontal mode.",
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

  settingsSearchPlaceholder: "Tìm kiếm cài đặt (vd: tốc độ, bộ nhớ đệm, lề, chạm đúp, truyện ẩn, nhật ký)...",
  settingsSearchClear: "Xóa tìm kiếm",
  settingsSearchEmpty: (q) => `Không có cài đặt nào khớp với "${q}".`,
  resetSectionBtn: "Đặt lại",
  verticalMarginLabel: (px) => `Lề trái/phải khi cuộn dọc (${px} px)`,
  verticalMarginDesc: "Thêm khoảng trống hai bên lề màn hình ở chế độ đọc dọc.",
  dimLevelDesc: "Điều chỉnh mức độ làm tối các trang nằm ngoài vùng đang tập trung.",
  horizontalDirDesc: "Chọn chiều đọc từ trái sang phải hoặc kiểu truyện Nhật từ phải sang trái.",
  pageGapDesc: "Khoảng cách giữa các trang bên trong cùng một nhóm trang ngang.",
  groupGapDesc: "Khoảng cách ngăn cách giữa các nhóm trang liên tiếp khi cuộn ngang.",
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
  settingsSearchPlaceholder: "搜索设置（如：限速、缓存、无间隙、双击、隐藏、日志）...",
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
  settingsSearchPlaceholder: "設定を検索...",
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
  settingsSearchPlaceholder: "Поиск настроек...",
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
  settingsSearchPlaceholder: "설정 검색...",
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
  settingsSearchPlaceholder: "ค้นหาการตั้งค่า...",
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
  // URL input controls (Part 5)
  clearUrlBtn: string;
  pasteUrlBtn: string;
  clipboardEmptyError: string;
  clipboardPermissionError: string;
  clipboardUnsupportedError: string;

  // Granular recognition & network error titles (Part 1)
  errDnsFailureTitle: (host: string) => string;
  errTlsFailureTitle: (host: string) => string;
  errRateLimitedTitle: string;
  errAccessRestrictedTitle: (host: string, status: number) => string;
  errApiFailureTitle: (service: string) => string;
  errMissingMetadataTitle: string;

  // Browse / Catalog page (Part 1.4 & 1.5)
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

  // Enriched Manga Detail metadata & chapter language filter
  mangaAltTitlesLabel: string;
  mangaAuthorsLabel: string;
  mangaArtistsLabel: string;
  mangaStatusLabel: string;
  mangaGenresLabel: string;
  mangaSynopsisLabel: string;
  mangaLangFilterLabel: string;
  mangaLangAll: string;

  // Reader navigation speed (Part 2.2)
  navigationSpeedLabel: (speed: number) => string;
  navigationSpeedDesc: string;

  // Diagnostics file export path display (Part 6)
  diagnosticsSavedTitle: string;
  diagnosticsCopyPathBtn: string;
  diagnosticsPathCopied: string;
  diagnosticsSaveFailed: (reason: string) => string;

  // Update checking explicit status (Part 7)
  releaseStatusUpToDate: (version: string) => string;
  releaseStatusChecking: string;
  releaseStatusServerUnavailable: string;
  releaseStatusInvalidMetadata: string;
  releaseStatusRateLimited: string;
  releaseStatusNetworkError: string;
  appFullscreenEnter: string;
  appFullscreenExit: string;

  // Horizontal RTL Reader End-of-Chapter Interstitial & Zones
  prevChapter: string;
  endCardFinishedLabel: string;
  endCardPagesSummary: (pages: number) => string;
  endCardMetadataHeading: string;
  endCardCreditsLabel: string;
  endCardCreditsPlaceholder: string;
  endCardSourceLabel: string;
  endCardReturnLastPage: string;
  zoneNextPageLabel: string;
  zonePrevPageLabel: string;
  zoneToggleHudLabel: string;
  horizontalNoGapLabel: string;
  horizontalNoGapDesc: string;

  // Compact Settings Tabs & Mobile Hub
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

  // Content display protection & per-manga settings
  errContentProtectedTitle: (host: string) => string;
  errContentProtectedDetail: string;
  openInBrowserBtn: string;
  perMangaSettingsBadge: string;
  perMangaSettingsHint: string;
  resetMangaSettingsBtn: string;
  toastMangaSettingsReset: string;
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
  endCardFinishedLabel: "Chapter Completed",
  endCardPagesSummary: (pages) => `${pages} ${pages === 1 ? "page" : "pages"} read`,
  endCardMetadataHeading: "Chapter Metadata & Credits",
  endCardCreditsLabel: "Credits",
  endCardCreditsPlaceholder: "Translation group credits unavailable",
  endCardSourceLabel: "Source",
  endCardReturnLastPage: "Back to Last Page",
  zoneNextPageLabel: "Next page",
  zonePrevPageLabel: "Previous page",
  zoneToggleHudLabel: "Toggle reader toolbar",
  horizontalNoGapLabel: "Join pages seamlessly",
  horizontalNoGapDesc: "Attach horizontal pages edge-to-edge with zero spacing between pages.",

  settingsTabGeneral: "General",
  settingsTabReader: "Reader",
  settingsTabFloating: "Floating",
  settingsTabNetwork: "Network & LAN",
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
  perMangaSettingsBadge: "Custom settings for this manga",
  perMangaSettingsHint: "Changes here apply only to this manga.",
  resetMangaSettingsBtn: "Reset to global default",
  toastMangaSettingsReset: "Restored global default reader settings for this manga.",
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
  endCardFinishedLabel: "Đã hoàn thành chương",
  endCardPagesSummary: (pages) => `Đã đọc ${pages} trang`,
  endCardMetadataHeading: "Thông tin chương & nhóm dịch",
  endCardCreditsLabel: "Nhóm dịch / Ghi công",
  endCardCreditsPlaceholder: "Chưa có thông tin nhóm dịch",
  endCardSourceLabel: "Nguồn",
  endCardReturnLastPage: "Quay lại trang cuối",
  zoneNextPageLabel: "Trang tiếp theo",
  zonePrevPageLabel: "Trang trước",
  zoneToggleHudLabel: "Ẩn/hiện thanh công cụ",
  horizontalNoGapLabel: "Dính liền các trang",
  horizontalNoGapDesc: "Nối liền các trang sát mép nhau không có khoảng cách ở chế độ cuộn ngang.",

  settingsTabGeneral: "Chung",
  settingsTabReader: "Trình đọc",
  settingsTabFloating: "Nút nổi",
  settingsTabNetwork: "Mạng & LAN",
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
  perMangaSettingsBadge: "Cài đặt riêng truyện này",
  perMangaSettingsHint: "Thay đổi ở đây chỉ áp dụng riêng cho truyện này.",
  resetMangaSettingsBtn: "Về mặc định chung",
  toastMangaSettingsReset: "Đã khôi phục cài đặt đọc mặc định chung cho truyện này.",
};

const V5_DICTIONARIES: Record<Language, V5Dictionary> = {
  en: V5_EN,
  vi: V5_VI,
  zh: V5_EN,
  ja: V5_EN,
  ru: V5_EN,
  ko: V5_EN,
  th: V5_EN,
};

export interface V6Dictionary {
  errGroupSourceDetection: string;
  errGroupChapterId: string;
  errGroupContentLoading: string;
  errGroupImageExtraction: string;
  errGroupAccessPermission: string;
  errGroupUnsupportedFormat: string;
  errGroupNetwork: string;

  errActionSignIn: string;
  errActionOpeningLogin: string;
  errActionOpenBrowserReading: string;
  errActionOpenOriginalSite: string;
  errActionNetworkSettings: string;
  errActionCopyDiagnostics: string;
  errDiagnosticsCopied: string;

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

  toastLoginSynced: string;
  toastLoginExternalOpened: string;

  accentColorTitle: string;
  accentColorDesc: string;
  accentModeLight: string;
  accentModeDark: string;
  accentCustomLabel: string;
  accentLowContrastHint: string;
  accentResetModeBtn: string;
  navOrderSection: string;
  navOrderDesc: string;
  navMoveUp: string;
  navMoveDown: string;
  navResetOrderBtn: string;
}

const V6_EN: V6Dictionary = {
  errGroupSourceDetection: "Source detection failure",
  errGroupChapterId: "Chapter identification failure",
  errGroupContentLoading: "Content loading failure",
  errGroupImageExtraction: "Image extraction failure",
  errGroupAccessPermission: "Access permission failure",
  errGroupUnsupportedFormat: "Unsupported technical format",
  errGroupNetwork: "Network & server issue",

  errActionSignIn: "Sign in via website",
  errActionOpeningLogin: "Waiting for sign-in...",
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

  toastLoginSynced: "Signed in! Session cookies synced, retrying...",
  toastLoginExternalOpened: "Opened sign-in page in external browser.",

  accentColorTitle: "Accent color",
  accentColorDesc: "Separate saved colors for Light and Dark modes",
  accentModeLight: "Light palette",
  accentModeDark: "Dark palette",
  accentCustomLabel: "Custom",
  accentLowContrastHint: "Low contrast on current surface — pick a stronger tone for better clarity.",
  accentResetModeBtn: "Default",
  navOrderSection: "Navigation order",
  navOrderDesc: "Reorder sidebar & bottom navigation tabs",
  navMoveUp: "Move up",
  navMoveDown: "Move down",
  navResetOrderBtn: "Reset order",
};

const V6_VI: V6Dictionary = {
  errGroupSourceDetection: "Lỗi nhận diện nguồn",
  errGroupChapterId: "Lỗi xác định chương",
  errGroupContentLoading: "Lỗi tải nội dung",
  errGroupImageExtraction: "Lỗi trích xuất ảnh",
  errGroupAccessPermission: "Lỗi quyền truy cập",
  errGroupUnsupportedFormat: "Định dạng kỹ thuật không hỗ trợ",
  errGroupNetwork: "Lỗi mạng & máy chủ",

  errActionSignIn: "Đăng nhập qua trang nguồn",
  errActionOpeningLogin: "Đang chờ đăng nhập...",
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

  toastLoginSynced: "Đã đăng nhập và đồng bộ phiên trình duyệt, đang thử lại...",
  toastLoginExternalOpened: "Đã mở trang đăng nhập trên trình duyệt ngoài.",

  accentColorTitle: "Màu chủ đạo",
  accentColorDesc: "Lưu màu riêng biệt cho chế độ Sáng và Tối",
  accentModeLight: "Màu nền sáng",
  accentModeDark: "Màu nền tối",
  accentCustomLabel: "Tùy chọn",
  accentLowContrastHint: "Độ tương phản hơi thấp so với nền hiện tại — nên chọn màu đậm hoặc sáng hơn.",
  accentResetModeBtn: "Mặc định",
  navOrderSection: "Thứ tự thanh điều hướng",
  navOrderDesc: "Sắp xếp vị trí Trang chủ, Nguồn, Đánh dấu, Lịch sử, Cài đặt",
  navMoveUp: "Đưa lên",
  navMoveDown: "Đưa xuống",
  navResetOrderBtn: "Đặt lại thứ tự",
};

const V6_DICTIONARIES: Record<Language, V6Dictionary> = {
  en: V6_EN,
  vi: V6_VI,
  zh: V6_EN,
  ja: V6_EN,
  ru: V6_EN,
  ko: V6_EN,
  th: V6_EN,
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

  // Local Multi-Format Comic Support (user-designated only)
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

  // External (.tachibk / .proto.gz) Backup Import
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

  // Per-Website Multi-Tag & Dynamic Filter Engine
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
  sourcesAddUrlPlaceholder: "https://example-comics.com",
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
  zh: V7_EN,
  ja: V7_EN,
  ru: V7_EN,
  ko: V7_EN,
  th: V7_EN,
};

interface V8Dictionary {
  landscapeAutoSpreadLabel: string;
}

const V8_EN: V8Dictionary = {
  landscapeAutoSpreadLabel: "Auto 2-page spread in landscape",
};

const V8_VI: V8Dictionary = {
  landscapeAutoSpreadLabel: "Tự động ghép 2 trang khi xoay ngang",
};

const V8_DICTIONARIES: Record<Language, V8Dictionary> = {
  en: V8_EN,
  vi: V8_VI,
  zh: V8_EN,
  ja: V8_EN,
  ru: V8_EN,
  ko: V8_EN,
  th: V8_EN,
};

interface V9Dictionary {
  // Native .rtmaga Backup (Settings -> Storage)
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

  // Reader Image Actions (Long-Press / Right-Click)
  readerImgActionTitle: (pageNum: number) => string;
  readerImgDownloadBtn: string;
  readerImgDownloadDesc: string;
  readerImgSetCoverBtn: string;
  readerImgSetCoverDesc: string;
  readerImgDownloadingToast: string;
  readerImgSavedToast: (location: string) => string;
  readerImgCoverUpdatedToast: string;

  // Manga Details Interactive Title & External Source Link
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
  zh: V9_EN,
  ja: V9_EN,
  ru: V9_EN,
  ko: V9_EN,
  th: V9_EN,
};

interface V10Dictionary {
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
  zh: V10_EN,
  ja: V10_EN,
  ru: V10_EN,
  ko: V10_EN,
  th: V10_EN,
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
  aiEngineLocalDesc: string;
  aiPillGgBadge: string;
  aiPillLocalBadge: string;
  aiPillGgFallbackBadge: string;
  aiPillContextBadge: string;
  aiStatusActiveEngine: (engine: string) => string;
  aiStatusOcrReady: string;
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
  aiEngineLocalDesc: "Context",
  aiPillGgBadge: "Quick Translate",
  aiPillLocalBadge: "Local AI",
  aiPillGgFallbackBadge: "Quick Translate (Auto)",
  aiPillContextBadge: "AI Context",
  aiStatusActiveEngine: (engine) => `Running: ${engine}`,
  aiStatusOcrReady: "OCR: Ready",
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
  a11yModelTier2Title: "Qwen3-VL-2B (High Accuracy)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "Ready",
  a11yStatusNotDownloaded: "Not Downloaded",
  a11yStatusDownloading: "Downloading",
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
  aiEngineLocalDesc: "Ngữ cảnh",
  aiPillGgBadge: "Dịch nhanh",
  aiPillLocalBadge: "AI cục bộ",
  aiPillGgFallbackBadge: "Dịch nhanh (Tự động)",
  aiPillContextBadge: "Ngữ cảnh AI",
  aiStatusActiveEngine: (engine) => `Đang chạy: ${engine}`,
  aiStatusOcrReady: "OCR: Sẵn sàng",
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
  a11yModelTier2Title: "Qwen3-VL-2B (Độ chính xác cao)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "Sẵn sàng",
  a11yStatusNotDownloaded: "Chưa tải",
  a11yStatusDownloading: "Đang tải",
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
  aiEngineLocalDesc: "上下文",
  aiPillGgBadge: "GG Translate",
  aiPillLocalBadge: "本地 AI",
  aiPillGgFallbackBadge: "GG Translate (回退)",
  aiPillContextBadge: "AI 上下文",
  aiStatusActiveEngine: (engine) => `当前引擎：${engine}`,
  aiStatusOcrReady: "OCR：就绪",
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
  a11yModelTier2Title: "Qwen3-VL-2B（高精度）",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "已就绪",
  a11yStatusNotDownloaded: "未下载",
  a11yStatusDownloading: "下载中",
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
  aiEngineLocalDesc: "文脈",
  aiPillGgBadge: "GG 翻訳",
  aiPillLocalBadge: "ローカル AI",
  aiPillGgFallbackBadge: "GG 翻訳 (フォールバック)",
  aiPillContextBadge: "AI 文脈",
  aiStatusActiveEngine: (engine) => `実行中: ${engine}`,
  aiStatusOcrReady: "OCR: 準備完了",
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
  a11yModelTier2Title: "Qwen3-VL-2B（高精度）",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "準備完了",
  a11yStatusNotDownloaded: "未ダウンロード",
  a11yStatusDownloading: "ダウンロード中",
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
  aiEngineLocalDesc: "Контекст",
  aiPillGgBadge: "GG Перевод",
  aiPillLocalBadge: "Локальный ИИ",
  aiPillGgFallbackBadge: "GG Перевод (Резерв)",
  aiPillContextBadge: "ИИ-контекст",
  aiStatusActiveEngine: (engine) => `Активно: ${engine}`,
  aiStatusOcrReady: "OCR: Готов",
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
  a11yModelTier2Title: "Qwen3-VL-2B (Высокая точность)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "Готово",
  a11yStatusNotDownloaded: "Не загружена",
  a11yStatusDownloading: "Загрузка",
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
  aiEngineLocalDesc: "문맥",
  aiPillGgBadge: "GG 번역",
  aiPillLocalBadge: "로컬 AI",
  aiPillGgFallbackBadge: "GG 번역 (대체)",
  aiPillContextBadge: "AI 문맥",
  aiStatusActiveEngine: (engine) => `실행 중: ${engine}`,
  aiStatusOcrReady: "OCR: 준비됨",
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
  a11yModelTier2Title: "Qwen3-VL-2B (고정확도)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "준비됨",
  a11yStatusNotDownloaded: "다운로드 안 됨",
  a11yStatusDownloading: "다운로드 중",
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
  aiEngineLocalDesc: "บริบท",
  aiPillGgBadge: "GG แปลภาษา",
  aiPillLocalBadge: "AI ในเครื่อง",
  aiPillGgFallbackBadge: "GG แปลภาษา (สำรอง)",
  aiPillContextBadge: "AI บริบท",
  aiStatusActiveEngine: (engine) => `กำลังทำงาน: ${engine}`,
  aiStatusOcrReady: "OCR: พร้อมใช้งาน",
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
  a11yModelTier2Title: "Qwen3-VL-2B (ความแม่นยำสูง)",
  a11yModelTier2Badge: "Qwen3-VL-2B",
  a11yStatusReady: "พร้อมใช้งาน",
  a11yStatusNotDownloaded: "ยังไม่ดาวน์โหลด",
  a11yStatusDownloading: "กำลังดาวน์โหลด",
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
  extSectionTitle: string;
  extAddRepoBtn: string;
  extInstallBtn: string;
  extImportModalTitle: string;
  extModeRepo: string;
  extModeUrl: string;
  extModeFile: string;
  extRepoUrlLabel: string;
  extRepoUrlPlaceholder: string;
  extRepoNameLabel: string;
  extRepoNamePlaceholder: string;
  extDirectUrlLabel: string;
  extDirectUrlPlaceholder: string;
  extLocalFileHint: string;
  extChooseFileBtn: string;
  extDropFileHint: string;
  extRepositoriesHeading: string;
  extInstalledHeading: string;
  extEmptyRepos: string;
  extEmptyInstalled: string;
  extRefreshRepoBtn: string;
  extRemoveBtn: string;
  extUninstallBtn: string;
  extBrowseEntriesBtn: string;
  extHideEntriesBtn: string;
  extInstallEntryBtn: string;
  extRepoCountLabel: (n: number) => string;
  extInstalledCountLabel: (n: number) => string;
  extLastSyncedLabel: (when: string) => string;
  extUnsupportedOsBadge: string;
  extSupportedBadge: string;
  extDisabledBadge: string;
  extToggleAria: string;
  extRepoAddedToast: (name: string) => string;
  extRepoRefreshedToast: (name: string) => string;
  extRepoRemovedToast: string;
  extInstalledToast: (name: string) => string;
  extRemovedToast: string;
  extErrInvalidTitle: string;
  extErrInvalidDetail: string;
  extErrUnsupportedOsTitle: string;
  extErrUnsupportedOsDetail: string;
  extErrNetworkTitle: string;
  readingNotifSection: string;
  readingNotifEnableLabel: string;
  readingNotifEnableDesc: string;
  readingNotifTimeoutLabel: string;
  readingNotifTimeout15m: string;
  readingNotifTimeout30m: string;
  readingNotifTimeout1h: string;
  readingNotifTimeout2h: string;
  readingNotifTimeoutOff: string;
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
  extSectionTitle: "Extensions & Repositories",
  extAddRepoBtn: "Add Repository",
  extInstallBtn: "Install Extension",
  extImportModalTitle: "Add Repository or Install Extension",
  extModeRepo: "Repository URL",
  extModeUrl: "Direct URL",
  extModeFile: "Local File",
  extRepoUrlLabel: "Repository URL",
  extRepoUrlPlaceholder: "https://example.com/index.json",
  extRepoNameLabel: "Repository name (optional)",
  extRepoNamePlaceholder: "Auto-detected from repository",
  extDirectUrlLabel: "Extension package or config URL",
  extDirectUrlPlaceholder: "https://example.com/extension.json",
  extLocalFileHint: "Select an extension package or configuration file from your device.",
  extChooseFileBtn: "Import Package",
  extDropFileHint: "Or drop an extension package or file here",
  extRepositoriesHeading: "Repositories",
  extInstalledHeading: "Installed Extensions",
  extEmptyRepos: "No repositories added yet.",
  extEmptyInstalled: "No extensions installed yet.",
  extRefreshRepoBtn: "Refresh",
  extRemoveBtn: "Remove",
  extUninstallBtn: "Uninstall",
  extBrowseEntriesBtn: "Entries",
  extHideEntriesBtn: "Hide",
  extInstallEntryBtn: "Install",
  extRepoCountLabel: (n: number) => (n === 1 ? "1 repository" : `${n} repositories`),
  extInstalledCountLabel: (n: number) => (n === 1 ? "1 extension" : `${n} extensions`),
  extLastSyncedLabel: (when: string) => `Synced ${when}`,
  extUnsupportedOsBadge: "Unsupported on this OS",
  extSupportedBadge: "Compatible",
  extDisabledBadge: "Disabled",
  extToggleAria: "Toggle extension enabled state",
  extRepoAddedToast: (name: string) => `Repository added: ${name}`,
  extRepoRefreshedToast: (name: string) => `Repository refreshed: ${name}`,
  extRepoRemovedToast: "Repository removed.",
  extInstalledToast: (name: string) => `Extension installed: ${name}`,
  extRemovedToast: "Extension uninstalled.",
  extErrInvalidTitle: "Invalid or unsupported extension or repository",
  extErrInvalidDetail:
    "The provided URL or file is not a recognized extension or repository.",
  extErrUnsupportedOsTitle: "Unsupported operating system",
  extErrUnsupportedOsDetail: "This extension is not supported on this operating system.",
  extErrNetworkTitle: "Network error",
  readingNotifSection: "Reading Progress Notification",
  readingNotifEnableLabel: "Show reading progress",
  readingNotifEnableDesc: "Silent notification to resume or open in pop-up",
  readingNotifTimeoutLabel: "Auto-dismiss after",
  readingNotifTimeout15m: "15m",
  readingNotifTimeout30m: "30m",
  readingNotifTimeout1h: "1h",
  readingNotifTimeout2h: "2h",
  readingNotifTimeoutOff: "Off",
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
  extSectionTitle: "Tiện ích mở rộng & Kho tiện ích",
  extAddRepoBtn: "Thêm kho tiện ích",
  extInstallBtn: "Cài đặt tiện ích mở rộng",
  extImportModalTitle: "Thêm kho tiện ích hoặc cài đặt tiện ích mở rộng",
  extModeRepo: "URL kho tiện ích",
  extModeUrl: "URL trực tiếp",
  extModeFile: "Tệp cục bộ",
  extRepoUrlLabel: "URL kho tiện ích",
  extRepoUrlPlaceholder: "https://example.com/index.json",
  extRepoNameLabel: "Tên kho tiện ích (tùy chọn)",
  extRepoNamePlaceholder: "Tự động nhận diện từ kho tiện ích",
  extDirectUrlLabel: "URL gói hoặc tệp cấu hình tiện ích",
  extDirectUrlPlaceholder: "https://example.com/extension.json",
  extLocalFileHint: "Chọn gói tiện ích hoặc tệp cấu hình từ thiết bị của bạn.",
  extChooseFileBtn: "Nhập gói tiện ích",
  extDropFileHint: "Hoặc kéo thả gói tiện ích hoặc tệp cấu hình vào đây",
  extRepositoriesHeading: "Kho tiện ích",
  extInstalledHeading: "Tiện ích mở rộng đã cài",
  extEmptyRepos: "Chưa thêm kho tiện ích nào.",
  extEmptyInstalled: "Chưa cài đặt tiện ích mở rộng nào.",
  extRefreshRepoBtn: "Làm mới",
  extRemoveBtn: "Xóa",
  extUninstallBtn: "Gỡ cài đặt",
  extBrowseEntriesBtn: "Danh sách",
  extHideEntriesBtn: "Thu gọn",
  extInstallEntryBtn: "Cài đặt",
  extRepoCountLabel: (n: number) => `${n} kho tiện ích`,
  extInstalledCountLabel: (n: number) => `${n} tiện ích mở rộng`,
  extLastSyncedLabel: (when: string) => `Đồng bộ ${when}`,
  extUnsupportedOsBadge: "Không hỗ trợ trên hệ điều hành này",
  extSupportedBadge: "Tương thích",
  extDisabledBadge: "Đã tắt",
  extToggleAria: "Bật hoặc tắt tiện ích mở rộng",
  extRepoAddedToast: (name: string) => `Đã thêm kho tiện ích: ${name}`,
  extRepoRefreshedToast: (name: string) => `Đã làm mới kho tiện ích: ${name}`,
  extRepoRemovedToast: "Đã xóa kho tiện ích.",
  extInstalledToast: (name: string) => `Đã cài đặt tiện ích mở rộng: ${name}`,
  extRemovedToast: "Đã gỡ cài đặt tiện ích mở rộng.",
  extErrInvalidTitle: "Tiện ích mở rộng hoặc kho tiện ích không hợp lệ",
  extErrInvalidDetail:
    "URL hoặc tệp đã cung cấp không phải là tiện ích mở rộng hoặc kho tiện ích hợp lệ.",
  extErrUnsupportedOsTitle: "Hệ điều hành không được hỗ trợ",
  extErrUnsupportedOsDetail: "Tiện ích mở rộng này không được hỗ trợ trên hệ điều hành hiện tại.",
  extErrNetworkTitle: "Lỗi mạng",
  readingNotifSection: "Thông báo tiến trình đọc",
  readingNotifEnableLabel: "Hiển thị tiến trình đọc",
  readingNotifEnableDesc: "Thông báo im lặng để đọc tiếp hoặc mở cửa sổ nổi",
  readingNotifTimeoutLabel: "Tự ẩn sau",
  readingNotifTimeout15m: "15 phút",
  readingNotifTimeout30m: "30 phút",
  readingNotifTimeout1h: "1 giờ",
  readingNotifTimeout2h: "2 giờ",
  readingNotifTimeoutOff: "Tắt",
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
  extSectionTitle: "扩展与仓库",
  extAddRepoBtn: "添加仓库",
  extInstallBtn: "安装扩展",
  extImportModalTitle: "添加仓库或安装扩展",
  extModeRepo: "仓库链接",
  extModeUrl: "直接链接",
  extModeFile: "本地文件",
  extRepoUrlLabel: "仓库 URL",
  extRepoUrlPlaceholder: "https://example.com/index.json",
  extRepoNameLabel: "仓库名称（可选）",
  extRepoNamePlaceholder: "自动从仓库读取",
  extDirectUrlLabel: "清单或安装包 URL",
  extDirectUrlPlaceholder: "https://example.com/manifest.json",
  extLocalFileHint: "从设备选择扩展清单或压缩安装包。",
  extChooseFileBtn: "导入扩展包",
  extDropFileHint: "或将扩展包/清单文件拖放到此处",
  extRepositoriesHeading: "仓库列表",
  extInstalledHeading: "已安装扩展",
  extEmptyRepos: "尚未添加任何仓库。",
  extEmptyInstalled: "尚未安装任何扩展。",
  extRefreshRepoBtn: "刷新",
  extRemoveBtn: "移除",
  extUninstallBtn: "卸载",
  extBrowseEntriesBtn: "条目",
  extHideEntriesBtn: "收起",
  extInstallEntryBtn: "安装",
  extRepoCountLabel: (n: number) => `${n} 个仓库`,
  extInstalledCountLabel: (n: number) => `${n} 个扩展`,
  extLastSyncedLabel: (when: string) => `同步于 ${when}`,
  extUnsupportedOsBadge: "当前系统不支持",
  extSupportedBadge: "兼容",
  extDisabledBadge: "已禁用",
  extToggleAria: "切换扩展启用状态",
  extRepoAddedToast: (name: string) => `已添加仓库：${name}`,
  extRepoRefreshedToast: (name: string) => `已刷新仓库：${name}`,
  extRepoRemovedToast: "已移除仓库。",
  extInstalledToast: (name: string) => `已安装扩展：${name}`,
  extRemovedToast: "已卸载扩展。",
  extErrInvalidTitle: "无效或不支持的扩展/仓库",
  extErrInvalidDetail: "提供的链接、清单或压缩包无法识别为有效的扩展或仓库。",
  extErrUnsupportedOsTitle: "不支持的操作系统",
  extErrUnsupportedOsDetail: "此扩展不支持当前操作系统。",
  extErrNetworkTitle: "网络错误",
  readingNotifSection: "阅读进度通知",
  readingNotifEnableLabel: "显示阅读进度",
  readingNotifEnableDesc: "静默通知，快速继续阅读或以悬浮窗打开",
  readingNotifTimeoutLabel: "自动关闭延迟",
  readingNotifTimeout15m: "15分钟",
  readingNotifTimeout30m: "30分钟",
  readingNotifTimeout1h: "1小时",
  readingNotifTimeout2h: "2小时",
  readingNotifTimeoutOff: "关闭",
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
  extSectionTitle: "拡張機能とリポジトリ",
  extAddRepoBtn: "リポジトリを追加",
  extInstallBtn: "拡張機能をインストール",
  extImportModalTitle: "リポジトリ追加 / 拡張機能インストール",
  extModeRepo: "リポジトリURL",
  extModeUrl: "直接URL",
  extModeFile: "ローカルファイル",
  extRepoUrlLabel: "リポジトリURL",
  extRepoUrlPlaceholder: "https://example.com/index.json",
  extRepoNameLabel: "リポジトリ名（任意）",
  extRepoNamePlaceholder: "リポジトリから自動取得",
  extDirectUrlLabel: "マニフェストまたはパッケージURL",
  extDirectUrlPlaceholder: "https://example.com/manifest.json",
  extLocalFileHint: "端末から拡張マニフェストまたはパッケージを選択してください。",
  extChooseFileBtn: "パッケージをインポート",
  extDropFileHint: "またはパッケージ/マニフェストをここにドロップ",
  extRepositoriesHeading: "リポジトリ",
  extInstalledHeading: "インストール済み拡張機能",
  extEmptyRepos: "リポジトリはまだ追加されていません。",
  extEmptyInstalled: "インストール済みの拡張機能はありません。",
  extRefreshRepoBtn: "更新",
  extRemoveBtn: "削除",
  extUninstallBtn: "アンインストール",
  extBrowseEntriesBtn: "一覧",
  extHideEntriesBtn: "閉じる",
  extInstallEntryBtn: "インストール",
  extRepoCountLabel: (n: number) => `${n} 件のリポジトリ`,
  extInstalledCountLabel: (n: number) => `${n} 件の拡張機能`,
  extLastSyncedLabel: (when: string) => `同期: ${when}`,
  extUnsupportedOsBadge: "このOSでは非対応",
  extSupportedBadge: "対応",
  extDisabledBadge: "無効",
  extToggleAria: "拡張機能の有効/無効を切り替え",
  extRepoAddedToast: (name: string) => `リポジトリを追加しました: ${name}`,
  extRepoRefreshedToast: (name: string) => `リポジトリを更新しました: ${name}`,
  extRepoRemovedToast: "リポジトリを削除しました。",
  extInstalledToast: (name: string) => `拡張機能をインストールしました: ${name}`,
  extRemovedToast: "拡張機能をアンインストールしました。",
  extErrInvalidTitle: "無効または未対応の拡張機能・リポジトリ",
  extErrInvalidDetail:
    "指定されたURL、マニフェスト、またはアーカイブは有効な拡張機能・リポジトリとして認識できませんでした。",
  extErrUnsupportedOsTitle: "非対応のOS",
  extErrUnsupportedOsDetail: "この拡張機能は現在のOSではサポートされていません。",
  extErrNetworkTitle: "ネットワークエラー",
  readingNotifSection: "読書進捗通知",
  readingNotifEnableLabel: "読書進捗を表示",
  readingNotifEnableDesc: "静音通知から続き読みやポップアップ表示",
  readingNotifTimeoutLabel: "自動消去までの時間",
  readingNotifTimeout15m: "15分",
  readingNotifTimeout30m: "30分",
  readingNotifTimeout1h: "1時間",
  readingNotifTimeout2h: "2時間",
  readingNotifTimeoutOff: "オフ",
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
  extSectionTitle: "Расширения и репозитории",
  extAddRepoBtn: "Добавить репозиторий",
  extInstallBtn: "Установить расширение",
  extImportModalTitle: "Добавить репозиторий или установить расширение",
  extModeRepo: "URL репозитория",
  extModeUrl: "Прямой URL",
  extModeFile: "Локальный файл",
  extRepoUrlLabel: "URL репозитория",
  extRepoUrlPlaceholder: "https://example.com/index.json",
  extRepoNameLabel: "Название (необязательно)",
  extRepoNamePlaceholder: "Определяется автоматически",
  extDirectUrlLabel: "URL манифеста или пакета",
  extDirectUrlPlaceholder: "https://example.com/manifest.json",
  extLocalFileHint: "Выберите файл манифеста или архив пакета на устройстве.",
  extChooseFileBtn: "Импорт пакета",
  extDropFileHint: "Или перетащите файл пакета / манифеста сюда",
  extRepositoriesHeading: "Репозитории",
  extInstalledHeading: "Установленные расширения",
  extEmptyRepos: "Репозитории пока не добавлены.",
  extEmptyInstalled: "Расширения пока не установлены.",
  extRefreshRepoBtn: "Обновить",
  extRemoveBtn: "Удалить",
  extUninstallBtn: "Удалить",
  extBrowseEntriesBtn: "Список",
  extHideEntriesBtn: "Скрыть",
  extInstallEntryBtn: "Установить",
  extRepoCountLabel: (n: number) => `Репозиториев: ${n}`,
  extInstalledCountLabel: (n: number) => `Расширений: ${n}`,
  extLastSyncedLabel: (when: string) => `Обновлено: ${when}`,
  extUnsupportedOsBadge: "Не поддерживается в этой ОС",
  extSupportedBadge: "Совместимо",
  extDisabledBadge: "Отключено",
  extToggleAria: "Переключить состояние расширения",
  extRepoAddedToast: (name: string) => `Репозиторий добавлен: ${name}`,
  extRepoRefreshedToast: (name: string) => `Репозиторий обновлён: ${name}`,
  extRepoRemovedToast: "Репозиторий удалён.",
  extInstalledToast: (name: string) => `Расширение установлено: ${name}`,
  extRemovedToast: "Расширение удалено.",
  extErrInvalidTitle: "Недопустимое или неподдерживаемое расширение/репозиторий",
  extErrInvalidDetail:
    "Указанный URL, манифест или архив не распознан как корректное расширение или репозиторий.",
  extErrUnsupportedOsTitle: "Неподдерживаемая ОС",
  extErrUnsupportedOsDetail: "Это расширение не поддерживается в текущей операционной системе.",
  extErrNetworkTitle: "Ошибка сети",
  readingNotifSection: "Уведомление о чтении",
  readingNotifEnableLabel: "Показывать прогресс чтения",
  readingNotifEnableDesc: "Тихое уведомление для продолжения или всплывающего окна",
  readingNotifTimeoutLabel: "Автоскрытие через",
  readingNotifTimeout15m: "15 мин",
  readingNotifTimeout30m: "30 мин",
  readingNotifTimeout1h: "1 ч",
  readingNotifTimeout2h: "2 ч",
  readingNotifTimeoutOff: "Выкл",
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
  extSectionTitle: "확장 프로그램 및 저장소",
  extAddRepoBtn: "저장소 추가",
  extInstallBtn: "확장 프로그램 설치",
  extImportModalTitle: "저장소 추가 또는 확장 프로그램 설치",
  extModeRepo: "저장소 URL",
  extModeUrl: "직접 URL",
  extModeFile: "로컬 파일",
  extRepoUrlLabel: "저장소 URL",
  extRepoUrlPlaceholder: "https://example.com/index.json",
  extRepoNameLabel: "저장소 이름(선택)",
  extRepoNamePlaceholder: "저장소에서 자동 감지",
  extDirectUrlLabel: "매니페스트 또는 패키지 URL",
  extDirectUrlPlaceholder: "https://example.com/manifest.json",
  extLocalFileHint: "기기에서 확장 매니페스트 또는 패키지 파일을 선택하세요.",
  extChooseFileBtn: "패키지 가져오기",
  extDropFileHint: "또는 패키지/매니페스트 파일을 여기에 끌어다 놓으세요",
  extRepositoriesHeading: "저장소",
  extInstalledHeading: "설치된 확장 프로그램",
  extEmptyRepos: "추가된 저장소가 없습니다.",
  extEmptyInstalled: "설치된 확장 프로그램이 없습니다.",
  extRefreshRepoBtn: "새로고침",
  extRemoveBtn: "제거",
  extUninstallBtn: "제거",
  extBrowseEntriesBtn: "목록",
  extHideEntriesBtn: "접기",
  extInstallEntryBtn: "설치",
  extRepoCountLabel: (n: number) => `저장소 ${n}개`,
  extInstalledCountLabel: (n: number) => `확장 ${n}개`,
  extLastSyncedLabel: (when: string) => `동기화: ${when}`,
  extUnsupportedOsBadge: "이 OS에서 지원되지 않음",
  extSupportedBadge: "호환됨",
  extDisabledBadge: "비활성화됨",
  extToggleAria: "확장 프로그램 활성화 전환",
  extRepoAddedToast: (name: string) => `저장소가 추가되었습니다: ${name}`,
  extRepoRefreshedToast: (name: string) => `저장소가 새로고침되었습니다: ${name}`,
  extRepoRemovedToast: "저장소가 제거되었습니다.",
  extInstalledToast: (name: string) => `확장 프로그램이 설치되었습니다: ${name}`,
  extRemovedToast: "확장 프로그램이 제거되었습니다.",
  extErrInvalidTitle: "잘못되었거나 지원되지 않는 확장/저장소",
  extErrInvalidDetail:
    "제공된 URL, 매니페스트 또는 아카이브를 유효한 확장 프로그램이나 저장소로 인식할 수 없습니다.",
  extErrUnsupportedOsTitle: "지원되지 않는 운영체제",
  extErrUnsupportedOsDetail: "이 확장 프로그램은 현재 운영체제에서 지원되지 않습니다.",
  extErrNetworkTitle: "네트워크 오류",
  readingNotifSection: "읽기 진행 알림",
  readingNotifEnableLabel: "읽기 진행 표시",
  readingNotifEnableDesc: "무음 알림으로 이어 읽기 또는 팝업 열기",
  readingNotifTimeoutLabel: "자동 닫기 시간",
  readingNotifTimeout15m: "15분",
  readingNotifTimeout30m: "30분",
  readingNotifTimeout1h: "1시간",
  readingNotifTimeout2h: "2시간",
  readingNotifTimeoutOff: "끄기",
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
  extSectionTitle: "ส่วนเสริมและคลังแหล่งข้อมูล",
  extAddRepoBtn: "เพิ่มคลังแหล่งข้อมูล",
  extInstallBtn: "ติดตั้งส่วนเสริม",
  extImportModalTitle: "เพิ่มคลังแหล่งข้อมูลหรือติดตั้งส่วนเสริม",
  extModeRepo: "URL คลังแหล่งข้อมูล",
  extModeUrl: "URL โดยตรง",
  extModeFile: "ไฟล์ในเครื่อง",
  extRepoUrlLabel: "URL คลังแหล่งข้อมูล",
  extRepoUrlPlaceholder: "https://example.com/index.json",
  extRepoNameLabel: "ชื่อคลัง (ไม่บังคับ)",
  extRepoNamePlaceholder: "ตรวจจับอัตโนมัติจากคลัง",
  extDirectUrlLabel: "URL ไฟล์ manifest หรือแพ็กเกจ",
  extDirectUrlPlaceholder: "https://example.com/manifest.json",
  extLocalFileHint: "เลือกไฟล์ manifest หรือไฟล์แพ็กเกจส่วนเสริมจากอุปกรณ์ของคุณ",
  extChooseFileBtn: "นำเข้าแพ็กเกจ",
  extDropFileHint: "หรือวางไฟล์แพ็กเกจ / manifest ที่นี่",
  extRepositoriesHeading: "คลังแหล่งข้อมูล",
  extInstalledHeading: "ส่วนเสริมที่ติดตั้งแล้ว",
  extEmptyRepos: "ยังไม่ได้เพิ่มคลังแหล่งข้อมูล",
  extEmptyInstalled: "ยังไม่ได้ติดตั้งส่วนเสริม",
  extRefreshRepoBtn: "รีเฟรช",
  extRemoveBtn: "ลบ",
  extUninstallBtn: "ถอนการติดตั้ง",
  extBrowseEntriesBtn: "รายการ",
  extHideEntriesBtn: "ซ่อน",
  extInstallEntryBtn: "ติดตั้ง",
  extRepoCountLabel: (n: number) => `${n} คลัง`,
  extInstalledCountLabel: (n: number) => `${n} ส่วนเสริม`,
  extLastSyncedLabel: (when: string) => `ซิงก์เมื่อ ${when}`,
  extUnsupportedOsBadge: "ไม่รองรับบนระบบปฏิบัติการนี้",
  extSupportedBadge: "รองรับ",
  extDisabledBadge: "ปิดใช้งาน",
  extToggleAria: "เปิดหรือปิดใช้งานส่วนเสริม",
  extRepoAddedToast: (name: string) => `เพิ่มคลังแล้ว: ${name}`,
  extRepoRefreshedToast: (name: string) => `รีเฟรชคลังแล้ว: ${name}`,
  extRepoRemovedToast: "ลบคลังแหล่งข้อมูลแล้ว",
  extInstalledToast: (name: string) => `ติดตั้งส่วนเสริมแล้ว: ${name}`,
  extRemovedToast: "ถอนการติดตั้งส่วนเสริมแล้ว",
  extErrInvalidTitle: "ส่วนเสริมหรือคลังแหล่งข้อมูลไม่ถูกต้องหรือไม่รองรับ",
  extErrInvalidDetail:
    "ไม่สามารถระบุ URL ไฟล์ manifest หรือไฟล์แพ็กเกจที่ระบุว่าเป็นส่วนเสริมหรือคลังที่ถูกต้องได้",
  extErrUnsupportedOsTitle: "ระบบปฏิบัติการไม่รองรับ",
  extErrUnsupportedOsDetail: "ส่วนเสริมนี้ไม่รองรับบนระบบปฏิบัติการนี้",
  extErrNetworkTitle: "ข้อผิดพลาดเครือข่าย",
  readingNotifSection: "การแจ้งเตือนความคืบหน้าการอ่าน",
  readingNotifEnableLabel: "แสดงความคืบหน้าการอ่าน",
  readingNotifEnableDesc: "การแจ้งเตือนแบบเงียบเพื่ออ่านต่อหรือเปิดหน้าต่างลอย",
  readingNotifTimeoutLabel: "ซ่อนอัตโนมัติหลัง",
  readingNotifTimeout15m: "15 นาที",
  readingNotifTimeout30m: "30 นาที",
  readingNotifTimeout1h: "1 ชม.",
  readingNotifTimeout2h: "2 ชม.",
  readingNotifTimeoutOff: "ปิด",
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
  jpPortalsSectionTitle: string;
  jpPortalsSectionDesc: string;
  jpPortalsCountLabel: (n: number) => string;
  jpPortalsSearchPlaceholder: string;
  jpPortalsLangFilterAll: string;
  jpPortalsLangFilterJa: string;
  jpPortalsBrowseBtn: string;
  jpPortalsPinBtn: string;
  jpPortalsPinnedBadge: string;
  jpPortalsPinnedToast: (name: string) => string;
  jpPortalsEmptySearch: string;
}

const V14_EN: V14Dictionary = {
  jpPortalsSectionTitle: "Japanese Official Portals",
  jpPortalsSectionDesc: "Built-in free Japanese publisher web portals with automatic URL support",
  jpPortalsCountLabel: (n: number) => `${n} portals`,
  jpPortalsSearchPlaceholder: "Filter Japanese portals...",
  jpPortalsLangFilterAll: "All",
  jpPortalsLangFilterJa: "JA · 日本語",
  jpPortalsBrowseBtn: "Browse",
  jpPortalsPinBtn: "Pin",
  jpPortalsPinnedBadge: "Pinned",
  jpPortalsPinnedToast: (name: string) => `Pinned to Sources: ${name}`,
  jpPortalsEmptySearch: "No Japanese portals match your filter.",
};

const V14_VI: V14Dictionary = {
  jpPortalsSectionTitle: "Cổng truyện Nhật miễn phí",
  jpPortalsSectionDesc: "Cổng truyện chính thức miễn phí của Nhật Bản, hỗ trợ nhận diện liên kết tự động",
  jpPortalsCountLabel: (n: number) => `${n} cổng`,
  jpPortalsSearchPlaceholder: "Lọc cổng truyện Nhật...",
  jpPortalsLangFilterAll: "Tất cả",
  jpPortalsLangFilterJa: "JA · 日本語",
  jpPortalsBrowseBtn: "Duyệt",
  jpPortalsPinBtn: "Ghim",
  jpPortalsPinnedBadge: "Đã ghim",
  jpPortalsPinnedToast: (name: string) => `Đã ghim vào Nguồn: ${name}`,
  jpPortalsEmptySearch: "Không có cổng truyện Nhật nào khớp với bộ lọc.",
};

const V14_ZH: V14Dictionary = {
  jpPortalsSectionTitle: "日本官方免费漫画平台",
  jpPortalsSectionDesc: "内置日本出版社官方免费漫画网站，支持粘贴链接自动解析",
  jpPortalsCountLabel: (n: number) => `${n} 个平台`,
  jpPortalsSearchPlaceholder: "筛选日本官方平台...",
  jpPortalsLangFilterAll: "全部",
  jpPortalsLangFilterJa: "JA · 日本語",
  jpPortalsBrowseBtn: "浏览",
  jpPortalsPinBtn: "固定",
  jpPortalsPinnedBadge: "已固定",
  jpPortalsPinnedToast: (name: string) => `已固定到书源：${name}`,
  jpPortalsEmptySearch: "没有符合条件的日本漫画平台。",
};

const V14_JA: V14Dictionary = {
  jpPortalsSectionTitle: "日本の公式無料マンガ",
  jpPortalsSectionDesc: "URLの自動認識に対応した日本公式Webマンガポータル",
  jpPortalsCountLabel: (n: number) => `${n} サイト`,
  jpPortalsSearchPlaceholder: "公式ポータルを検索...",
  jpPortalsLangFilterAll: "すべて",
  jpPortalsLangFilterJa: "JA · 日本語",
  jpPortalsBrowseBtn: "開く",
  jpPortalsPinBtn: "ピン留め",
  jpPortalsPinnedBadge: "登録済み",
  jpPortalsPinnedToast: (name: string) => `ソースにピン留めしました: ${name}`,
  jpPortalsEmptySearch: "一致する公式ポータルが見つかりません。",
};

const V14_RU: V14Dictionary = {
  jpPortalsSectionTitle: "Официальные японские порталы",
  jpPortalsSectionDesc: "Встроенные официальные бесплатные веб-порталы манги Японии",
  jpPortalsCountLabel: (n: number) => `Порталов: ${n}`,
  jpPortalsSearchPlaceholder: "Поиск японских порталов...",
  jpPortalsLangFilterAll: "Все",
  jpPortalsLangFilterJa: "JA · 日本語",
  jpPortalsBrowseBtn: "Открыть",
  jpPortalsPinBtn: "Закрепить",
  jpPortalsPinnedBadge: "Закреплено",
  jpPortalsPinnedToast: (name: string) => `Закреплено в источниках: ${name}`,
  jpPortalsEmptySearch: "Подходящие японские порталы не найдены.",
};

const V14_KO: V14Dictionary = {
  jpPortalsSectionTitle: "일본 공식 무료 만화 포털",
  jpPortalsSectionDesc: "URL 자동 인식을 지원하는 일본 공식 웹 만화 포털",
  jpPortalsCountLabel: (n: number) => `${n}개 포털`,
  jpPortalsSearchPlaceholder: "일본 포털 검색...",
  jpPortalsLangFilterAll: "전체",
  jpPortalsLangFilterJa: "JA · 日本語",
  jpPortalsBrowseBtn: "탐색",
  jpPortalsPinBtn: "고정",
  jpPortalsPinnedBadge: "고정됨",
  jpPortalsPinnedToast: (name: string) => `소스에 고정됨: ${name}`,
  jpPortalsEmptySearch: "일치하는 일본 포털이 없습니다.",
};

const V14_TH: V14Dictionary = {
  jpPortalsSectionTitle: "พอร์ทัลมังงะญี่ปุ่นทางการฟรี",
  jpPortalsSectionDesc: "เว็บมังงะญี่ปุ่นทางการฟรีในตัว รองรับการวางลิงก์อัตโนมัติ",
  jpPortalsCountLabel: (n: number) => `${n} พอร์ทัล`,
  jpPortalsSearchPlaceholder: "ค้นหาพอร์ทัลญี่ปุ่น...",
  jpPortalsLangFilterAll: "ทั้งหมด",
  jpPortalsLangFilterJa: "JA · 日本語",
  jpPortalsBrowseBtn: "เรียกดู",
  jpPortalsPinBtn: "ปักหมุด",
  jpPortalsPinnedBadge: "ปักหมุดแล้ว",
  jpPortalsPinnedToast: (name: string) => `ปักหมุดไปยังแหล่งที่มาแล้ว: ${name}`,
  jpPortalsEmptySearch: "ไม่พบพอร์ทัลมังงะญี่ปุ่นที่ตรงกัน",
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

  syncQrAlt: string;
  syncUnknownPeer: string;
  syncDevicePcFallback: string;
  syncDevicePhoneFallback: string;

  dirLtrShort: string;
  dirRtlShort: string;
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

  syncQrAlt: "RtMaga LAN Sync QR Code",
  syncUnknownPeer: "Unknown device",
  syncDevicePcFallback: "PC",
  syncDevicePhoneFallback: "Phone",

  dirLtrShort: "LTR",
  dirRtlShort: "RTL",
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

  syncQrAlt: "Mã QR đồng bộ LAN RtMaga",
  syncUnknownPeer: "Thiết bị không xác định",
  syncDevicePcFallback: "Máy tính",
  syncDevicePhoneFallback: "Điện thoại",

  dirLtrShort: "Trái → Phải",
  dirRtlShort: "Phải → Trái",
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

  syncQrAlt: "RtMaga 局域网同步二维码",
  syncUnknownPeer: "未知设备",
  syncDevicePcFallback: "电脑",
  syncDevicePhoneFallback: "手机",

  dirLtrShort: "左→右",
  dirRtlShort: "右→左",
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

  syncQrAlt: "RtMaga LAN 同期 QR コード",
  syncUnknownPeer: "不明な端末",
  syncDevicePcFallback: "PC",
  syncDevicePhoneFallback: "スマートフォン",

  dirLtrShort: "左→右",
  dirRtlShort: "右→左",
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

  syncQrAlt: "QR-код LAN-синхронизации RtMaga",
  syncUnknownPeer: "Неизвестное устройство",
  syncDevicePcFallback: "ПК",
  syncDevicePhoneFallback: "Телефон",

  dirLtrShort: "Слева→",
  dirRtlShort: "←Справа",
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

  syncQrAlt: "RtMaga LAN 동기화 QR 코드",
  syncUnknownPeer: "알 수 없는 기기",
  syncDevicePcFallback: "PC",
  syncDevicePhoneFallback: "휴대전화",

  dirLtrShort: "좌→우",
  dirRtlShort: "우→좌",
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

  syncQrAlt: "คิวอาร์โค้ดซิงค์ LAN ของ RtMaga",
  syncUnknownPeer: "อุปกรณ์ที่ไม่รู้จัก",
  syncDevicePcFallback: "คอมพิวเตอร์",
  syncDevicePhoneFallback: "โทรศัพท์",

  dirLtrShort: "ซ้าย→ขวา",
  dirRtlShort: "ขวา→ซ้าย",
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
  if (providerId === "mullvad" && profileId === "default") return t.netProfileDefaultUnfiltered;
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

export type FullDictionary = Dictionary &
  V3Dictionary &
  V4Dictionary &
  V5Dictionary &
  V6Dictionary &
  V7Dictionary &
  V8Dictionary &
  V9Dictionary &
  V10Dictionary &
  V11Dictionary &
  V12Dictionary &
  V13Dictionary &
  V14Dictionary &
  V15Dictionary &
  FlexCardDictionary;

const DICTIONARIES: Record<Language, Dictionary> = { en, vi, zh, ja, ru, ko, th };

export function getDict(lang: Language): FullDictionary {
  return {
    ...(DICTIONARIES[lang] ?? en),
    ...(V3_DICTIONARIES[lang] ?? V3_EN),
    ...(V4_DICTIONARIES[lang] ?? V4_EN),
    ...(V5_DICTIONARIES[lang] ?? V5_EN),
    ...(V6_DICTIONARIES[lang] ?? V6_EN),
    ...(V7_DICTIONARIES[lang] ?? V7_EN),
    ...(V8_DICTIONARIES[lang] ?? V8_EN),
    ...(V9_DICTIONARIES[lang] ?? V9_EN),
    ...(V10_DICTIONARIES[lang] ?? V10_EN),
    ...(V11_DICTIONARIES[lang] ?? V11_EN),
    ...(V12_DICTIONARIES[lang] ?? V12_EN),
    ...(V13_DICTIONARIES[lang] ?? V13_EN),
    ...(V14_DICTIONARIES[lang] ?? V14_EN),
    ...(V15_DICTIONARIES[lang] ?? V15_EN),
    ...(FLEX_CARD_DICTIONARIES[lang] ?? FLEX_CARD_DICTIONARIES.en),
  };
}

export function getLocale(lang: Language): string {
  return LANGUAGE_OPTIONS.find((o) => o.code === lang)?.locale ?? "en-US";
}
