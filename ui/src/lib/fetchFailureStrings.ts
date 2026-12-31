export const FETCH_FAILURE_STRINGS = {
  dnsPrimaryHost: "one.one.one.one",
  dnsSecondaryHost: "dns.google",
  networkBlockedTitle: "Trang bị nhà mạng chặn",
  networkBlockedDnsGuide:
    "Nhà mạng đang chặn trang này. Vào Cài đặt > Mạng & Internet > DNS riêng tư (HyperOS: Cài đặt > Kết nối & chia sẻ > DNS riêng tư) > Tên máy chủ nhà cung cấp DNS riêng tư > nhập one.one.one.one (Cloudflare, ưu tiên). Vẫn lỗi thì thử dns.google (Google).",
  networkBlockedVpnNeeded:
    "Nhà mạng đang chặn kết nối (SNI/IP reset). Chế độ 1.1.1.1 chỉ đổi DNS sẽ không vượt qua được; hãy bật 1.1.1.1 chế độ WARP hoặc VPN toàn hệ thống rồi bấm Thử lại.",
  networkBlockedSwitchDns: (currentDns: string) =>
    `Nhà mạng đang chặn trang này. Thiết bị đang dùng DNS riêng tư (${currentDns}). Hãy đổi sang one.one.one.one (Cloudflare, ưu tiên) hoặc dns.google (Google) trong Cài đặt > Mạng & Internet > DNS riêng tư (HyperOS: Cài đặt > Kết nối & chia sẻ > DNS riêng tư).`,
  copyHostBtn: "Sao chép tên máy chủ",
  copiedHostToast: "Đã sao chép one.one.one.one",
  openNetworkSettingsBtn: "Mở cài đặt mạng",
  retryBtn: "Thử lại",
  cancelBtn: "Hủy",
  confirmBtn: "Xác nhận",
  challengeTitle: "Xác minh bảo mật",
  challengePrompt:
    "Trang này cần xác minh bạn là người thật. Hoàn tất captcha trên trình duyệt rồi bấm Xong.",
  challengeStartBtn: "Bắt đầu",
  challengeDoneBtn: "Xong",
  challengeConfirmTitle: "Bạn đã xác nhận chưa?",
  challengeConfirmBody:
    "Chọn Có để ứng dụng thử lấy truyện lại. Chọn Không để mở lại trang xác minh captcha.",
  challengeConfirmYesBtn: "Có",
  challengeConfirmNoBtn: "Không",
  challengeUnbypassableTitle: "Không thể vượt qua captcha",
  challengeUnbypassableBody: (url: string) =>
    `Không thể vượt qua captcha của URL (${url}). Bấm Xác nhận để đọc trên trình duyệt (tự động lưu lịch sử đọc và lịch sử chapter).`,
  challengeVerifiedToast: "Đã xác minh",
  challengeTimedOutTitle: "Hết thời gian xác minh",
  challengeTimedOutBody:
    "Quá thời gian chờ xác minh (5 phút). Bấm Thử lại để mở lại trang xác minh.",
  challengeFailedBody: "Không thể hoàn tất xác minh. Bấm Thử lại để mở lại.",
  canvasTitle: "Trang dùng canvas",
  canvasPrompt:
    "Không thể lấy truyện từ trang này vì trang dùng canvas. Chuyển sang đọc bằng WebView của app?",
  readerCloseBtn: "Đóng",
  readerBookmarkBtn: "Lưu",
  readerBookmarkedBtn: "Đã lưu",
  readerTranslateBtn: "Dịch AI",
  readerTranslatingStatus: "Đang dịch...",
  readerTranslateOnStatus: "Dịch AI · chờ dừng cuộn",
  readerTranslateNoTextStatus: "Không thấy chữ",
  readerTranslateDoneStatus: (count: number) => `AI · ${count} khung`,
  tryNormalModeBtn: "Thử lại chế độ thường",
  normalModeRestoredToast: "Đã chuyển lại chế độ thường",
  offlineTitle: "Không có kết nối",
  offlineBody: "Không có kết nối mạng. Kiểm tra Wi-Fi hoặc dữ liệu di động rồi thử lại.",
  timeoutTitle: "Hết thời gian chờ",
  timeoutBody: "Kết nối tới trang quá chậm hoặc bị quá thời gian chờ. Bấm Thử lại.",
  webviewUnavailableTitle: "WebView không khả dụng",
  webviewUnavailableBody:
    "Android WebView gặp lỗi hoặc không khả dụng trên thiết bị này. Hãy kiểm tra hoặc cập nhật Android System WebView rồi thử lại.",
  otherErrorTitle: "Không thể tải trang",
  loginWarningTitle: "Trang yêu cầu đăng nhập",
  loginExpiredTitle: "Phiên đăng nhập đã hết hạn",
  loginWarningBody:
    "Trang này yêu cầu đăng nhập để xem nội dung. Cảnh báo: một số trang web cấm công cụ tự động và tài khoản có thể bị hạn chế hoặc khóa. Ứng dụng không đọc hay lưu mật khẩu của bạn.",
  loginContinueBtn: "Tiếp tục",
  loginDoneBtn: "Xong",
  loginCloseBtn: "Đóng",
  loginHttpsOnlyNotice: "Chỉ cho phép truy cập liên kết HTTPS trong cửa sổ đăng nhập.",
  loginGoogleBlockedTitle: "Đăng nhập Google bị chặn",
  loginGoogleBlockedBody:
    "Google chặn đăng nhập trong WebView nhúng (disallowed_useragent). Hãy dùng cách đăng nhập khác như email và mật khẩu của trang web.",
  loginOfflineNotice: "Mất kết nối mạng. Kiểm tra Wi-Fi hoặc dữ liệu di động rồi thử lại.",
  loginNotDetectedTitle: "Chưa phát hiện đăng nhập",
  loginNotDetectedBody:
    "Không thấy phiên đăng nhập mới. Hãy đăng nhập xong trên trang web rồi mới bấm Xong.",
  loginRetryFailedTitle: "Đăng nhập không thành công",
  loginRetryFailedBody:
    "Ứng dụng đã thử lại 1 lần sau khi đăng nhập nhưng trang vẫn yêu cầu đăng nhập. Kiểm tra lại tài khoản hoặc quyền truy cập.",
  loginTimedOutTitle: "Hết thời gian đăng nhập",
  loginTimedOutBody: "Cửa sổ đăng nhập đã quá thời gian chờ. Bấm Thử lại để mở lại.",
  paidContentTitle: "Chương trả phí chưa mua",
  paidContentBody:
    "Nội dung này yêu cầu mua chương hoặc gói trả phí trên trang gốc. Ứng dụng không hỗ trợ vượt tường phí.",
} as const;

export const FETCH_FAILURE_STRINGS_EN = {
  dnsPrimaryHost: "one.one.one.one",
  dnsSecondaryHost: "dns.google",
  networkBlockedTitle: "Connection blocked by network",
  networkBlockedDnsGuide:
    "Your ISP is blocking this site. Open Settings > Network & Internet > Private DNS (HyperOS: Settings > Connection & sharing > Private DNS) > Private DNS provider hostname > enter one.one.one.one (Cloudflare, recommended), or try dns.google (Google).",
  networkBlockedVpnNeeded:
    "Your ISP is resetting connections (SNI/IP block). 1.1.1.1 DNS-only mode cannot bypass this; enable 1.1.1.1 WARP mode or a system VPN, then tap Retry.",
  networkBlockedSwitchDns: (currentDns: string) =>
    `Your ISP is blocking this site. Your device currently uses Private DNS (${currentDns}). Switch to one.one.one.one (Cloudflare, recommended) or dns.google (Google) in Settings > Network & Internet > Private DNS (HyperOS: Settings > Connection & sharing > Private DNS).`,
  copyHostBtn: "Copy hostname",
  copiedHostToast: "Copied one.one.one.one",
  openNetworkSettingsBtn: "Open network settings",
  retryBtn: "Retry",
  cancelBtn: "Cancel",
  confirmBtn: "Confirm",
  challengeTitle: "Security verification",
  challengePrompt:
    "This site requires human verification. Complete the captcha in the browser, then tap Done.",
  challengeStartBtn: "Start",
  challengeDoneBtn: "Done",
  challengeConfirmTitle: "Did you finish verification?",
  challengeConfirmBody:
    "Choose Yes to retry loading the manga. Choose No to reopen the verification page.",
  challengeConfirmYesBtn: "Yes",
  challengeConfirmNoBtn: "No",
  challengeUnbypassableTitle: "Verification could not be bypassed",
  challengeUnbypassableBody: (url: string) =>
    `Could not bypass verification for (${url}). Tap Confirm to read in the in-app WebView (reading and chapter history are saved automatically).`,
  challengeVerifiedToast: "Verified",
  challengeTimedOutTitle: "Verification timed out",
  challengeTimedOutBody:
    "Verification timed out (5 minutes). Tap Retry to reopen the verification page.",
  challengeFailedBody: "Could not complete verification. Tap Retry to try again.",
  canvasTitle: "Canvas-protected page",
  canvasPrompt:
    "This page uses protected canvas rendering. Switch to reading in the in-app WebView?",
  readerCloseBtn: "Close",
  readerBookmarkBtn: "Save",
  readerBookmarkedBtn: "Saved",
  readerTranslateBtn: "AI",
  readerTranslatingStatus: "Translating...",
  readerTranslateOnStatus: "AI Translate · ready",
  readerTranslateNoTextStatus: "No text",
  readerTranslateDoneStatus: (count: number) => `AI · ${count}`,
  tryNormalModeBtn: "Try normal mode",
  normalModeRestoredToast: "Switched back to normal mode",
  offlineTitle: "No internet connection",
  offlineBody: "No network connection detected. Check Wi-Fi or mobile data and retry.",
  timeoutTitle: "Connection timed out",
  timeoutBody: "The connection to this site was too slow or timed out. Tap Retry.",
  webviewUnavailableTitle: "WebView unavailable",
  webviewUnavailableBody:
    "Android WebView failed or is unavailable on this device. Check or update Android System WebView and try again.",
  otherErrorTitle: "Unable to load page",
  loginWarningTitle: "Sign in required",
  loginExpiredTitle: "Login session expired",
  loginWarningBody:
    "This site requires signing in to view content. Warning: some websites prohibit automated tools and accounts may be restricted or suspended. The app never reads or stores your password.",
  loginContinueBtn: "Continue",
  loginDoneBtn: "Done",
  loginCloseBtn: "Close",
  loginHttpsOnlyNotice: "Only HTTPS links are allowed in the sign-in view.",
  loginGoogleBlockedTitle: "Google sign-in blocked",
  loginGoogleBlockedBody:
    "Google blocks sign-in in embedded WebViews (disallowed_useragent). Use another sign-in method such as email and password.",
  loginOfflineNotice: "Network connection lost. Check Wi-Fi or mobile data and try again.",
  loginNotDetectedTitle: "Sign-in not detected",
  loginNotDetectedBody:
    "No new login session was detected. Complete signing in on the page before tapping Done.",
  loginRetryFailedTitle: "Unable to access after sign-in",
  loginRetryFailedBody:
    "Retried once after sign-in, but the site still requires authentication. Check your account or access permissions.",
  loginTimedOutTitle: "Sign-in timed out",
  loginTimedOutBody: "The sign-in window timed out. Tap Retry to open it again.",
  paidContentTitle: "Paid chapter locked",
  paidContentBody:
    "This content requires purchasing the chapter or a paid subscription on the original site. The app does not bypass paywalls.",
} as const;

export type FetchFailureStrings =
  | typeof FETCH_FAILURE_STRINGS
  | typeof FETCH_FAILURE_STRINGS_EN;

export function getFetchFailureStrings(lang?: string): FetchFailureStrings {
  return lang === "vi" ? FETCH_FAILURE_STRINGS : FETCH_FAILURE_STRINGS_EN;
}
