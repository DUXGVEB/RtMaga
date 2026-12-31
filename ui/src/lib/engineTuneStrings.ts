import type { Language } from "./types.ts";

export interface EngineTuneStrings {
  tuneEngineLabel: string;
  reportWrongLabel: string;
  undoLabel: string;
  saveLabel: string;
  savedLabel: string;
  savedFilterToast: string;
  restoredAllFiltersToast: string;
  confirmLevelAria: string;
  levelOriginal: string;
  cancelBtn: string;
  continueBtn: string;
  confirmBtn: string;
  doneBtn: string;
  forceStopBtn: string;
  restoreOldRuleBtn: string;
  openInWebViewBtn: string;
  readInAppReaderBtn: string;
  mangaScopeWarning: string;
  sourceScopeWarning: string;
  chapterScopeWarning: string;
  waitDoNotExitWarning: string;
  waitTestingFiltersNote: string;
  previewTitle: string;
  previewAddedBadge: string;
  previewRemovedBadge: string;
  previewNoChanges: string;
  previewCrossCheckPassed: (count: number) => string;
  previewCrossCheckFailed: string;
  reportWrongTitle: string;
  reportWrongHint: string;
  clearTargetBtn: string;
  clearAllPickedBtn: string;
  pickerBrowseMode: string;
  pickerSelectMode: string;
  pickerConfirmTitle: string;
  canvasChoiceTitle: string;
  canvasChoiceBody: string;
  canvasNoHtmlHint: string;
  canvasReportWrongWarning: string;
  exhaustedSuggestWebView: string;
  captchaPromptTitle: string;
  captchaStillBlocked: string;
  recoveryNoticeToast: string;
  expansionImagesFailed: (count: number) => string;
  forceStoppedPrefix: string;
  reasonUserStop: string;
  reasonBackgrounded: string;
  reasonScreenOff: string;
  reasonPhoneCall: string;
  reasonNetworkLost: string;
  reasonLowMemory: string;
  reasonLowStorage: string;
  reasonWebViewCrash: string;
  reasonTimeout60s: string;
  reasonEmptyChapters: string;
  mangaTargets: {
    story_images: string;
    title: string;
    cover: string;
    tags: string;
    chapter_list: string;
    prev_chapter: string;
    next_chapter: string;
    home_button: string;
  };
  sourceTargets: {
    manga_cards: string;
    title: string;
    cover: string;
    next_page: string;
    tag_filter: string;
    search_box: string;
  };
}

const VI_STRINGS: EngineTuneStrings = {
  tuneEngineLabel: "Tùy chỉnh engine",
  reportWrongLabel: "Báo sai",
  undoLabel: "Undo",
  saveLabel: "Save",
  savedLabel: "Đã lưu",
  savedFilterToast: "Đã lưu bộ lọc hiện tại cho truyện này.",
  restoredAllFiltersToast: "Đã khôi phục toàn bộ bộ lọc cho truyện này.",
  confirmLevelAria: "Áp dụng mức",
  levelOriginal: "0",
  cancelBtn: "Hủy",
  continueBtn: "Tiếp tục",
  confirmBtn: "Xác nhận",
  doneBtn: "Xong",
  forceStopBtn: "Force stop",
  restoreOldRuleBtn: "Khôi phục cách lấy cũ",
  openInWebViewBtn: "Đọc bằng WebView",
  readInAppReaderBtn: "Đọc bằng trình đọc của app",
  mangaScopeWarning: "Trình chỉnh sửa engine này sẽ mở rộng hoặc thu hẹp phạm vi lấy ảnh",
  sourceScopeWarning: "Trình chỉnh sửa engine này sẽ mở rộng hoặc thu hẹp phạm vi lấy truyện",
  chapterScopeWarning: "Trình chỉnh sửa engine này sẽ mở rộng hoặc thu hẹp phạm vi tìm chap",
  waitDoNotExitWarning: "Không được thoát app lúc này. Thoát sẽ dừng ngay và giữ kết quả cũ.",
  waitTestingFiltersNote: "Đang thử bộ lọc",
  previewTitle: "Xem trước",
  previewAddedBadge: "Thêm",
  previewRemovedBadge: "Xóa",
  previewNoChanges: "Không có thay đổi nào.",
  previewCrossCheckPassed: (count: number) => `Đã kiểm tra trên mục khác: lấy được ${count} kết quả.`,
  previewCrossCheckFailed: "Kiểm tra trên mục khác chưa khớp.",
  reportWrongTitle: "Báo sai",
  reportWrongHint: "Chọn mục cần sửa để chạm trên trang, mục chưa chọn để engine tự nhận.",
  clearTargetBtn: "Hủy vùng đã chọn",
  clearAllPickedBtn: "Hủy tất cả vùng đã chọn",
  pickerBrowseMode: "Duyệt",
  pickerSelectMode: "Chọn",
  pickerConfirmTitle: "Xác nhận?",
  canvasChoiceTitle: "Phát hiện truyện dùng canvas",
  canvasChoiceBody: "Chọn cách đọc chương này. Trình đọc của app chỉ hiện ảnh HTML/CSS.",
  canvasNoHtmlHint: "Trang này không có ảnh HTML/CSS.",
  canvasReportWrongWarning:
    "Báo sai với truyện dùng canvas có thể làm sai lệch nhận diện về sau và không cải thiện, ưu tiên đọc bằng WebView.",
  exhaustedSuggestWebView: "Đã thử hết bộ lọc nhưng chưa khớp. Giữ kết quả cũ, gợi ý đọc bằng WebView.",
  captchaPromptTitle: "Giải captcha để tiếp tục",
  captchaStillBlocked: "Trang vẫn bị chặn sau khi giải captcha. Giữ kết quả cũ, gợi ý đọc bằng WebView.",
  recoveryNoticeToast: "Tác vụ tùy chỉnh trước đã bị dừng đột ngột. App giữ nguyên engine cũ.",
  expansionImagesFailed: (count: number) =>
    `Đã giữ nhóm ảnh gốc. ${count} ảnh mở rộng thêm bị lỗi.`,
  forceStoppedPrefix: "Đã dừng tác vụ và giữ kết quả cũ:",
  reasonUserStop: "Người dùng đã bấm Force stop",
  reasonBackgrounded: "Đã rời khỏi ứng dụng",
  reasonScreenOff: "Màn hình đã tắt",
  reasonPhoneCall: "Có cuộc gọi che ứng dụng",
  reasonNetworkLost: "Mất kết nối mạng",
  reasonLowMemory: "Thiết bị sắp hết RAM",
  reasonLowStorage: "Thiết bị sắp hết bộ nhớ",
  reasonWebViewCrash: "WebView gặp sự cố",
  reasonTimeout60s: "Quá 60 giây không tiến triển",
  reasonEmptyChapters: "Kết quả ra 0 chap, giữ nguyên danh sách cũ",
  mangaTargets: {
    story_images: "Ảnh truyện",
    title: "Tên truyện",
    cover: "Bìa",
    tags: "Tag",
    chapter_list: "Danh sách chương",
    prev_chapter: "Chap trước",
    next_chapter: "Chap tiếp theo",
    home_button: "Nút trang chủ",
  },
  sourceTargets: {
    manga_cards: "Ô truyện",
    title: "Tên truyện",
    cover: "Bìa",
    next_page: "Trang tiếp theo",
    tag_filter: "Lọc tag",
    search_box: "Ô tìm kiếm",
  },
};

const EN_STRINGS: EngineTuneStrings = {
  tuneEngineLabel: "Tune engine",
  reportWrongLabel: "Report wrong",
  undoLabel: "Undo",
  saveLabel: "Save",
  savedLabel: "Saved",
  savedFilterToast: "Saved current filter for this manga.",
  restoredAllFiltersToast: "Restored all filters for this manga.",
  confirmLevelAria: "Apply level",
  levelOriginal: "0",
  cancelBtn: "Cancel",
  continueBtn: "Continue",
  confirmBtn: "Confirm",
  doneBtn: "Done",
  forceStopBtn: "Force stop",
  restoreOldRuleBtn: "Restore previous rule",
  openInWebViewBtn: "Read in WebView",
  readInAppReaderBtn: "Read in app reader",
  mangaScopeWarning: "This engine editor expands or narrows the image extraction range",
  sourceScopeWarning: "This engine editor expands or narrows the manga list range",
  chapterScopeWarning: "This engine editor expands or narrows the chapter search range",
  waitDoNotExitWarning: "Do not exit the app now. Leaving stops immediately and keeps the old result.",
  waitTestingFiltersNote: "Testing filters",
  previewTitle: "Preview",
  previewAddedBadge: "Added",
  previewRemovedBadge: "Removed",
  previewNoChanges: "No changes detected.",
  previewCrossCheckPassed: (count: number) => `Cross-check verified: extracted ${count} items.`,
  previewCrossCheckFailed: "Cross-check did not find matching items.",
  reportWrongTitle: "Report wrong",
  reportWrongHint: "Tap any target to pick it on the page. Unselected targets stay automatic.",
  clearTargetBtn: "Clear selected area",
  clearAllPickedBtn: "Clear all selected",
  pickerBrowseMode: "Browse",
  pickerSelectMode: "Select",
  pickerConfirmTitle: "Confirm?",
  canvasChoiceTitle: "Canvas reader detected",
  canvasChoiceBody: "Choose how to read this chapter. The app reader shows HTML/CSS images only.",
  canvasNoHtmlHint: "No HTML/CSS images found on this page.",
  canvasReportWrongWarning:
    "Reporting wrong on canvas manga can distort future recognition without improving results. Reading in WebView is recommended.",
  exhaustedSuggestWebView: "No filter matched all picked targets. Kept the old result; try reading in WebView.",
  captchaPromptTitle: "Complete verification to continue",
  captchaStillBlocked: "Still blocked after verification. Kept the old result; try reading in WebView.",
  recoveryNoticeToast: "The previous tuning task was interrupted. Kept the existing engine.",
  expansionImagesFailed: (count: number) =>
    `Kept baseline images. ${count} added expansion image(s) failed.`,
  forceStoppedPrefix: "Task stopped and old result kept:",
  reasonUserStop: "Stopped by user",
  reasonBackgrounded: "App moved to background",
  reasonScreenOff: "Screen locked",
  reasonPhoneCall: "Interrupted by phone call",
  reasonNetworkLost: "Network connection lost",
  reasonLowMemory: "Device RAM is low",
  reasonLowStorage: "Device storage is low",
  reasonWebViewCrash: "WebView crashed",
  reasonTimeout60s: "No progress for 60 seconds",
  reasonEmptyChapters: "Result had 0 chapters, kept previous list",
  mangaTargets: {
    story_images: "Story images",
    title: "Manga title",
    cover: "Cover",
    tags: "Tags",
    chapter_list: "Chapter list",
    prev_chapter: "Previous chapter",
    next_chapter: "Next chapter",
    home_button: "Home button",
  },
  sourceTargets: {
    manga_cards: "Manga cards",
    title: "Manga title",
    cover: "Cover",
    next_page: "Next page",
    tag_filter: "Tag filter",
    search_box: "Search box",
  },
};

const EXTRA_LABELS: Partial<Record<Language, Partial<EngineTuneStrings>>> = {
  zh: {
    tuneEngineLabel: "调整引擎",
    reportWrongLabel: "报告错误",
    undoLabel: "撤销",
    saveLabel: "保存",
    savedLabel: "已保存",
    savedFilterToast: "已为该漫画保存当前筛选器。",
    restoredAllFiltersToast: "已为该漫画恢复全部筛选器。",
    confirmLevelAria: "应用级别",
    cancelBtn: "取消",
    continueBtn: "继续",
    confirmBtn: "确认",
    doneBtn: "完成",
    forceStopBtn: "强制停止",
    restoreOldRuleBtn: "恢复旧规则",
    openInWebViewBtn: "使用 WebView 阅读",
    readInAppReaderBtn: "使用应用阅读器",
    previewTitle: "预览",
    previewAddedBadge: "新增",
    previewRemovedBadge: "删除",
    clearTargetBtn: "取消已选区域",
    clearAllPickedBtn: "清除所有已选",
    expansionImagesFailed: (count: number) =>
      `已保留原始图片组。${count} 张扩展新增图片加载失败。`,
    chapterScopeWarning: "此引擎编辑器将扩大或缩小章节查找范围",
    reasonEmptyChapters: "结果为 0 章节，已保留旧列表",
  },
  ja: {
    tuneEngineLabel: "エンジン調整",
    reportWrongLabel: "誤検出を報告",
    undoLabel: "元に戻す",
    saveLabel: "保存",
    savedLabel: "保存済み",
    savedFilterToast: "この作品の現在のフィルターを保存しました。",
    restoredAllFiltersToast: "この作品の全フィルターを復元しました。",
    confirmLevelAria: "レベルを適用",
    cancelBtn: "キャンセル",
    continueBtn: "続行",
    confirmBtn: "確認",
    doneBtn: "完了",
    forceStopBtn: "強制停止",
    restoreOldRuleBtn: "以前のルールを復元",
    openInWebViewBtn: "WebViewで読む",
    readInAppReaderBtn: "アプリリーダーで読む",
    previewTitle: "プレビュー",
    previewAddedBadge: "追加",
    previewRemovedBadge: "削除",
    clearTargetBtn: "選択範囲を解除",
    clearAllPickedBtn: "選択をすべて解除",
    expansionImagesFailed: (count: number) =>
      `元の画像グループを保持しました。追加拡張画像 ${count} 件が失敗しました。`,
    chapterScopeWarning: "このエンジン編集ではチャプター検索範囲を拡大または縮小します",
    reasonEmptyChapters: "0話になったため以前のリストを保持しました",
  },
  ko: {
    tuneEngineLabel: "엔진 조정",
    reportWrongLabel: "오류 신고",
    undoLabel: "되돌리기",
    saveLabel: "저장",
    savedLabel: "저장됨",
    savedFilterToast: "이 작품의 현재 필터를 저장했습니다.",
    restoredAllFiltersToast: "이 작품의 모든 필터를 복원했습니다.",
    confirmLevelAria: "단계 적용",
    cancelBtn: "취소",
    continueBtn: "계속",
    confirmBtn: "확인",
    doneBtn: "완료",
    forceStopBtn: "강제 중지",
    restoreOldRuleBtn: "이전 규칙 복원",
    openInWebViewBtn: "WebView로 읽기",
    readInAppReaderBtn: "앱 리더로 읽기",
    previewTitle: "미리보기",
    previewAddedBadge: "추가",
    previewRemovedBadge: "삭제",
    clearTargetBtn: "선택 영역 취소",
    clearAllPickedBtn: "선택 항목 모두 취소",
    expansionImagesFailed: (count: number) =>
      `기본 이미지 그룹을 유지했습니다. 추가 확장 이미지 ${count}개가 실패했습니다.`,
    chapterScopeWarning: "이 엔진 편집기는 챕터 검색 범위를 넓히거나 좁힙니다",
    reasonEmptyChapters: "챕터가 0개여서 기존 목록을 유지했습니다",
  },
  ru: {
    tuneEngineLabel: "Настроить движок",
    reportWrongLabel: "Сообщить об ошибке",
    undoLabel: "Отменить",
    saveLabel: "Сохранить",
    savedLabel: "Сохранено",
    savedFilterToast: "Текущий фильтр сохранён для этой манги.",
    restoredAllFiltersToast: "Все фильтры восстановлены для этой манги.",
    confirmLevelAria: "Применить уровень",
    cancelBtn: "Отмена",
    continueBtn: "Продолжить",
    confirmBtn: "Подтвердить",
    doneBtn: "Готово",
    forceStopBtn: "Остановить",
    restoreOldRuleBtn: "Восстановить старое правило",
    openInWebViewBtn: "Читать в WebView",
    readInAppReaderBtn: "Читать в приложении",
    previewTitle: "Предпросмотр",
    previewAddedBadge: "Добавлено",
    previewRemovedBadge: "Удалено",
    clearTargetBtn: "Сбросить выбор",
    clearAllPickedBtn: "Сбросить все выбранные",
    expansionImagesFailed: (count: number) =>
      `Базовая группа сохранена. Ошибка загрузки ${count} доп. изображений.`,
    chapterScopeWarning: "Этот редактор движка расширяет или сужает диапазон поиска глав",
    reasonEmptyChapters: "Найдено 0 глав, прежний список сохранён",
  },
  th: {
    tuneEngineLabel: "ปรับแต่งเอนจิน",
    reportWrongLabel: "แจ้งข้อผิดพลาด",
    undoLabel: "เลิกทำ",
    saveLabel: "บันทึก",
    savedLabel: "บันทึกแล้ว",
    savedFilterToast: "บันทึกตัวกรองปัจจุบันสำหรับเรื่องนี้แล้ว",
    restoredAllFiltersToast: "กู้คืนตัวกรองทั้งหมดสำหรับเรื่องนี้แล้ว",
    confirmLevelAria: "ใช้ระดับนี้",
    cancelBtn: "ยกเลิก",
    continueBtn: "ดำเนินการต่อ",
    confirmBtn: "ยืนยัน",
    doneBtn: "เสร็จสิ้น",
    forceStopBtn: "บังคับหยุด",
    restoreOldRuleBtn: "กู้คืนกฎเดิม",
    openInWebViewBtn: "อ่านด้วย WebView",
    readInAppReaderBtn: "อ่านด้วยตัวอ่านของแอป",
    previewTitle: "ตัวอย่าง",
    previewAddedBadge: "เพิ่ม",
    previewRemovedBadge: "ลบ",
    clearTargetBtn: "ยกเลิกส่วนที่เลือก",
    clearAllPickedBtn: "ล้างที่เลือกทั้งหมด",
    expansionImagesFailed: (count: number) =>
      `เก็บกลุ่มภาพเดิมไว้แล้ว ภาพที่ขยายเพิ่มล้มเหลว ${count} ภาพ`,
    chapterScopeWarning: "ตัวปรับแต่งเอนจินนี้จะขยายหรือลดขอบเขตการค้นหาตอน",
    reasonEmptyChapters: "ผลลัพธ์เป็น 0 ตอน จึงเก็บรายการเดิมไว้",
  },
};

export function getEngineTuneStrings(lang: Language): EngineTuneStrings {
  if (lang === "vi") return VI_STRINGS;
  if (lang === "en") return EN_STRINGS;
  return { ...EN_STRINGS, ...(EXTRA_LABELS[lang] ?? {}) };
}

export function formatForceStopReason(reason: string | null | undefined, s: EngineTuneStrings): string {
  switch (reason) {
    case "user_force_stop":
      return s.reasonUserStop;
    case "backgrounded":
      return s.reasonBackgrounded;
    case "screen_off":
      return s.reasonScreenOff;
    case "phone_call":
      return s.reasonPhoneCall;
    case "network_lost":
      return s.reasonNetworkLost;
    case "low_memory":
      return s.reasonLowMemory;
    case "low_storage":
      return s.reasonLowStorage;
    case "webview_crash":
      return s.reasonWebViewCrash;
    case "timeout_60s":
      return s.reasonTimeout60s;
    case "empty_chapters":
      return s.reasonEmptyChapters;
    default:
      return reason || s.reasonUserStop;
  }
}
