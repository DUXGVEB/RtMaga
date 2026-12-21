export const FETCH_FAILURE_STRINGS = {
  dnsPrimaryHost: "one.one.one.one",
  dnsSecondaryHost: "dns.google",
  networkBlockedTitle: "Trang bị nhà mạng chặn",
  networkBlockedDnsGuide:
    "Nhà mạng đang chặn trang này. Vào Cài đặt > Mạng & Internet > DNS riêng tư (HyperOS: Cài đặt > Kết nối & chia sẻ > DNS riêng tư) > Tên máy chủ nhà cung cấp DNS riêng tư > nhập one.one.one.one (Cloudflare, ưu tiên). Vẫn lỗi thì thử dns.google (Google).",
  networkBlockedVpnNeeded:
    "Nhà mạng đang chặn trang này. DNS riêng tư không đủ để mở trang (chặn SNI/IP hoặc đã bật DNS riêng tư), cần bật VPN hoặc Cloudflare WARP rồi thử lại.",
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
    "Trang này cần xác minh bạn là người thật. Chỉ cần làm 1 lần cho trang này.",
  challengeStartBtn: "Bắt đầu",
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
} as const;
