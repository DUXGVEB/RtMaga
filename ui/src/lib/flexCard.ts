import type { Language } from "./types";

export type FlexCardAspectRatio = "4:5" | "9:16";
export type FlexCardBgMode = "solid" | "radiant";
export type FlexCardStaticPreset = "720p" | "1080p" | "2K" | "4K";
export type FlexCardGifPreset = "360p" | "480p";
export type FlexCardExportFormat = "png" | "gif";
export type FlexCardLogoVariant = "light" | "dark";

export const FLEX_TEXT_SCALE_MIN = 0.85;
export const FLEX_TEXT_SCALE_MAX = 1.25;
export const FLEX_TEXT_SCALE_STEP = 0.05;

export const FLEX_NOTE_BUDGET_MIN = 150;
export const FLEX_NOTE_BUDGET_MAX = 200;

export const RADIANT_GIF_FRAME_COUNT = 40;
export const RADIANT_GIF_FRAME_DELAY_MS = 60;
export const RADIANT_GIF_LOOP_DURATION_MS =
  RADIANT_GIF_FRAME_COUNT * RADIANT_GIF_FRAME_DELAY_MS;

export const FLEX_STATIC_PRESETS: readonly FlexCardStaticPreset[] = [
  "720p",
  "1080p",
  "2K",
  "4K",
];

export const FLEX_GIF_PRESETS: readonly FlexCardGifPreset[] = ["360p", "480p"];

/**
 * Single immutable drop-shadow preset toggled strictly On/Off (zero customization controls).
 */
export const FIXED_DROP_SHADOW_PRESET = Object.freeze({
  coverBlurRatio: 0.048,
  coverOffsetYRatio: 0.024,
  coverColor: "rgba(0, 0, 0, 0.38)",
  elementBlurRatio: 0.018,
  elementOffsetYRatio: 0.008,
  elementColor: "rgba(0, 0, 0, 0.24)",
  textBlurRatio: 0.014,
  textOffsetYRatio: 0.005,
  textColorDarkBg: "rgba(0, 0, 0, 0.34)",
  textColorLightBg: "rgba(15, 23, 42, 0.14)",
});

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface HsvColor {
  /** Hue in degrees `[0, 360)`. */
  h: number;
  /** Saturation in `[0, 1]`. */
  s: number;
  /** Value (brightness) in `[0, 1]`. */
  v: number;
}

export interface RadiantStops {
  primary: string;
  secondary: string;
  tertiary: string;
  orbA: string;
  orbB: string;
}

export interface FlexCardContrastTheme {
  isLightBackground: boolean;
  luminance: number;
  contrastRatio: number;
  logoVariant: FlexCardLogoVariant;
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
  pillBg: string;
  pillBorder: string;
  panelBg: string;
  panelBorder: string;
  cardBorder: string;
  completedBg: string;
  completedText: string;
  logoSquircleBg: string;
  logoPaperFill: string;
  logoInkFill: string;
  logoAccentFill: string;
}

export interface FlexCardCoverTransform {
  zoom: number;
  /** Horizontal pan in `[-1, 1]`. */
  panX: number;
  /** Vertical pan in `[-1, 1]`. */
  panY: number;
}

export interface FlexCardNoteBudgetInput {
  aspectRatio: FlexCardAspectRatio;
  textScale: number;
  titleLength: number;
  selectedTagCount: number;
  showChapterStats: boolean;
  showStatus: boolean;
  hasStatus: boolean;
  showScanlationGroup: boolean;
  hasScanlationGroup: boolean;
  showAgeRating: boolean;
  hasAgeRating: boolean;
}

export interface FlexCardNotePreview {
  /** Original user input — NEVER mutated when space shrinks. */
  rawText: string;
  /** Text rendered on card preview/export (truncated with `...` only when overflowing). */
  displayedText: string;
  charCount: number;
  budget: number;
  isOverflowing: boolean;
  overflowChars: number;
}

export interface FlexCardComposerState {
  title: string;
  aspectRatio: FlexCardAspectRatio;
  bgMode: FlexCardBgMode;
  bgColor: string;
  textScale: number;
  dropShadowsEnabled: boolean;
  selectedTags: string[];
  totalChapters: number;
  chaptersRead: number;
  showChapterStats: boolean;
  status: string | null;
  showStatus: boolean;
  scanlationGroup: string | null;
  showScanlationGroup: boolean;
  ageRating: string | null;
  showAgeRating: boolean;
  personalNote: string;
  showPersonalNote: boolean;
  coverTransform: FlexCardCoverTransform;
}

export interface FlexCardResolvedRenderState {
  target: "static" | "radiant_gif";
  aspectRatio: FlexCardAspectRatio;
  bgMode: FlexCardBgMode;
  bgColor: string;
  radiantStops: RadiantStops;
  contrast: FlexCardContrastTheme;
  textScale: number;
  dropShadowsEnabled: boolean;
  title: string;
  includeCover: true;
  includeTitle: true;
  /** Anti-crop invariant: always true, never toggleable. */
  includeBrandLockup: true;
  brandAnchor: "beneath_title";
  includeAnimatedRadiantBg: boolean;
  bakeChromaticAberration: boolean;
  selectedTags: string[];
  showChapterStats: boolean;
  totalChapters: number;
  chaptersRead: number;
  isReadingCompleted: boolean;
  readingPercent: number;
  status: string | null;
  scanlationGroup: string | null;
  ageRating: string | null;
  personalNoteDisplayed: string;
  coverTransform: FlexCardCoverTransform;
}

export interface FlexCardRect {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
}

export interface FlexCardLayoutMetrics {
  width: number;
  height: number;
  cardRadius: number;
  padX: number;
  padY: number;
  coverRect: FlexCardRect;
  baseTitleFontSize: number;
  titleFontSize: number;
  titleLineHeight: number;
  /** Strictly locked to ~1/3 of BASE title size (independent of `textScale`). */
  brandIconSize: number;
  brandFontSize: number;
  brandLockupHeight: number;
  brandGapFromTitle: number;
  brandAnchor: "beneath_title";
  metaFontSize: number;
  tagFontSize: number;
  noteFontSize: number;
  sectionGap: number;
}

export interface FlexCardRenderLabels {
  chaptersShort: string;
  completedBadge: string;
  ageRatingPrefix: string;
}

export interface FlexCardRenderPayload {
  resolved: FlexCardResolvedRenderState;
  width: number;
  height: number;
  labels: FlexCardRenderLabels;
}

export interface FlexCardMediaSaveResult {
  saved: boolean;
  cancelled: boolean;
  fileName: string;
  savedPath: string | null;
  uri: string | null;
  bytes: number;
}

export interface FlexCardClipboardResult {
  copied: boolean;
  mimeType: string;
  mode: string;
  bytes: number;
}

export interface FlexCardShareResult {
  shared: boolean;
  mimeType: string;
  mode: string;
  bytes: number;
}

export interface FlexCardDictionary {
  flexCardShareBtn: string;
  flexCardModalTitle: string;
  flexCardClose: string;
  flexCardAspectRatioLabel: string;
  flexCardAspectPost: string;
  flexCardAspectStory: string;
  flexCardBgModeLabel: string;
  flexCardBgSolid: string;
  flexCardBgRadiant: string;
  flexCardColorWheelLabel: string;
  flexCardLightnessLabel: string;
  flexCardPaletteSwatchesLabel: string;
  flexCardCoverSectionLabel: string;
  flexCardUseCustomCover: string;
  flexCardUploadCover: string;
  flexCardResetCover: string;
  flexCardCoverZoom: string;
  flexCardCoverPanX: string;
  flexCardCoverPanY: string;
  flexCardCoverDragHint: string;
  flexCardFieldsSectionLabel: string;
  flexCardTagsLabel: string;
  flexCardStatsToggle: string;
  flexCardStatusToggle: string;
  flexCardGroupToggle: string;
  flexCardAgeRatingToggle: string;
  flexCardDropShadowToggle: string;
  flexCardTextScaleLabel: string;
  flexCardPersonalNoteLabel: string;
  flexCardPersonalNotePlaceholder: string;
  flexCardNoteOverflowWarning: (over: number, count: number, max: number) => string;
  flexCardExportFormatLabel: string;
  flexCardExportStaticLabel: string;
  flexCardExportGifLabel: string;
  flexCardGifRadiantOnlyHint: string;
  flexCardGifMinimalNote: string;
  flexCardResolutionLabel: string;
  flexCardSaveBtn: string;
  flexCardCopyBtn: string;
  flexCardRetryCover: string;
  flexCardExportingStatic: string;
  flexCardExportingGif: string;
  flexCardSavedToast: (name: string) => string;
  flexCardCopiedToast: string;
  flexCardSharedToast: string;
  flexCardExportErrorToast: string;
  flexCardChaptersUnit: string;
  flexCardCompletedShort: string;
}

const FLEX_DICT_EN: FlexCardDictionary = {
  flexCardShareBtn: "Share",
  flexCardModalTitle: "Flex Share Card",
  flexCardClose: "Close",
  flexCardAspectRatioLabel: "Aspect Ratio",
  flexCardAspectPost: "4:5 Post",
  flexCardAspectStory: "9:16 Story",
  flexCardBgModeLabel: "Background",
  flexCardBgSolid: "Solid",
  flexCardBgRadiant: "Radiant",
  flexCardColorWheelLabel: "Color",
  flexCardLightnessLabel: "Brightness",
  flexCardPaletteSwatchesLabel: "Cover Palette",
  flexCardCoverSectionLabel: "Cover Framing",
  flexCardUseCustomCover: "Custom Cover",
  flexCardUploadCover: "Choose Image",
  flexCardResetCover: "Reset",
  flexCardCoverZoom: "Zoom",
  flexCardCoverPanX: "Horizontal Pan",
  flexCardCoverPanY: "Vertical Pan",
  flexCardCoverDragHint: "Drag cover to reposition",
  flexCardFieldsSectionLabel: "Card Details",
  flexCardTagsLabel: "Tags",
  flexCardStatsToggle: "Reading Progress",
  flexCardStatusToggle: "Status",
  flexCardGroupToggle: "Translation Group",
  flexCardAgeRatingToggle: "Age Rating",
  flexCardDropShadowToggle: "Drop Shadow",
  flexCardTextScaleLabel: "Text Scale",
  flexCardPersonalNoteLabel: "Personal Note",
  flexCardPersonalNotePlaceholder: "Add a short impression or recommendation…",
  flexCardNoteOverflowWarning: (over, count, max) =>
    `${over} characters over current card space (${count}/${max}) — preview shortened with …`,
  flexCardExportFormatLabel: "Export",
  flexCardExportStaticLabel: "Static PNG",
  flexCardExportGifLabel: "Radiant GIF",
  flexCardGifRadiantOnlyHint: "Switch background to Radiant to unlock GIF export",
  flexCardGifMinimalNote: "Radiant GIF keeps only the cover, radiant motion, title, and RtMaga mark.",
  flexCardResolutionLabel: "Quality",
  flexCardSaveBtn: "Save",
  flexCardCopyBtn: "Copy to Clipboard",
  flexCardRetryCover: "Retry Cover",
  flexCardExportingStatic: "Creating image…",
  flexCardExportingGif: "Creating Radiant GIF…",
  flexCardSavedToast: (name) => `Saved ${name}`,
  flexCardCopiedToast: "Copied share card to clipboard",
  flexCardSharedToast: "Share sheet opened",
  flexCardExportErrorToast: "Failed to export share card",
  flexCardChaptersUnit: "Ch.",
  flexCardCompletedShort: "100% Completed",
};

const FLEX_DICT_VI: FlexCardDictionary = {
  flexCardShareBtn: "Chia sẻ",
  flexCardModalTitle: "Thẻ chia sẻ",
  flexCardClose: "Đóng",
  flexCardAspectRatioLabel: "Tỷ lệ khung hình",
  flexCardAspectPost: "4:5 Bài đăng",
  flexCardAspectStory: "9:16 Tin",
  flexCardBgModeLabel: "Nền thẻ",
  flexCardBgSolid: "Màu đơn sắc",
  flexCardBgRadiant: "Chuyển sắc rạng rỡ",
  flexCardColorWheelLabel: "Màu sắc",
  flexCardLightnessLabel: "Độ sáng",
  flexCardPaletteSwatchesLabel: "Bảng màu từ bìa",
  flexCardCoverSectionLabel: "Khung ảnh bìa",
  flexCardUseCustomCover: "Ảnh bìa tùy chỉnh",
  flexCardUploadCover: "Chọn ảnh",
  flexCardResetCover: "Đặt lại",
  flexCardCoverZoom: "Thu phóng",
  flexCardCoverPanX: "Dịch ngang",
  flexCardCoverPanY: "Dịch dọc",
  flexCardCoverDragHint: "Kéo ảnh bìa để căn khung",
  flexCardFieldsSectionLabel: "Thông tin thẻ",
  flexCardTagsLabel: "Thẻ",
  flexCardStatsToggle: "Tiến độ đọc",
  flexCardStatusToggle: "Trạng thái",
  flexCardGroupToggle: "Nhóm dịch",
  flexCardAgeRatingToggle: "Giới hạn độ tuổi",
  flexCardDropShadowToggle: "Đổ bóng",
  flexCardTextScaleLabel: "Cỡ chữ",
  flexCardPersonalNoteLabel: "Nhận xét cá nhân",
  flexCardPersonalNotePlaceholder: "Viết cảm nhận ngắn hoặc lời giới thiệu…",
  flexCardNoteOverflowWarning: (over, count, max) =>
    `Vượt quá ${over} ký tự so với không gian thẻ (${count}/${max}) — bản xem trước tự rút gọn bằng dấu …`,
  flexCardExportFormatLabel: "Xuất thẻ",
  flexCardExportStaticLabel: "Ảnh PNG",
  flexCardExportGifLabel: "GIF chuyển sắc",
  flexCardGifRadiantOnlyHint: "Chuyển nền sang Chuyển sắc rạng rỡ để bật xuất GIF",
  flexCardGifMinimalNote: "GIF chuyển sắc chỉ giữ ảnh bìa, nền chuyển động, tên truyện và biểu trưng RtMaga.",
  flexCardResolutionLabel: "Độ phân giải",
  flexCardSaveBtn: "Lưu",
  flexCardCopyBtn: "Sao chép vào bộ nhớ tạm",
  flexCardRetryCover: "Tải lại ảnh bìa",
  flexCardExportingStatic: "Đang tạo ảnh…",
  flexCardExportingGif: "Đang tạo GIF chuyển sắc…",
  flexCardSavedToast: (name) => `Đã lưu ${name}`,
  flexCardCopiedToast: "Đã sao chép thẻ chia sẻ vào bộ nhớ tạm",
  flexCardSharedToast: "Đã mở chia sẻ thẻ",
  flexCardExportErrorToast: "Không thể xuất thẻ chia sẻ",
  flexCardChaptersUnit: "Chương",
  flexCardCompletedShort: "100% Đã hoàn thành",
};

const FLEX_DICT_ZH: FlexCardDictionary = {
  flexCardShareBtn: "分享",
  flexCardModalTitle: "漫画分享卡片",
  flexCardClose: "关闭",
  flexCardAspectRatioLabel: "画面比例",
  flexCardAspectPost: "4:5 帖子",
  flexCardAspectStory: "9:16 故事",
  flexCardBgModeLabel: "背景模式",
  flexCardBgSolid: "纯色",
  flexCardBgRadiant: "流光渐变",
  flexCardColorWheelLabel: "颜色",
  flexCardLightnessLabel: "亮度",
  flexCardPaletteSwatchesLabel: "封面取色",
  flexCardCoverSectionLabel: "封面构图",
  flexCardUseCustomCover: "自定义封面",
  flexCardUploadCover: "选择图片",
  flexCardResetCover: "重置",
  flexCardCoverZoom: "缩放",
  flexCardCoverPanX: "水平偏移",
  flexCardCoverPanY: "垂直偏移",
  flexCardCoverDragHint: "拖动封面调整位置",
  flexCardFieldsSectionLabel: "卡片信息",
  flexCardTagsLabel: "标签",
  flexCardStatsToggle: "阅读进度",
  flexCardStatusToggle: "连载状态",
  flexCardGroupToggle: "汉化组",
  flexCardAgeRatingToggle: "年龄分级",
  flexCardDropShadowToggle: "元素投影",
  flexCardTextScaleLabel: "文字缩放",
  flexCardPersonalNoteLabel: "个人短评",
  flexCardPersonalNotePlaceholder: "写一句简短评价或推荐语…",
  flexCardNoteOverflowWarning: (over, count, max) =>
    `超出当前卡片容量 ${over} 字（${count}/${max}）— 预览将以 … 截断`,
  flexCardExportFormatLabel: "导出格式",
  flexCardExportStaticLabel: "静态 PNG",
  flexCardExportGifLabel: "流光 GIF",
  flexCardGifRadiantOnlyHint: "切换为流光渐变背景即可导出动态 GIF",
  flexCardGifMinimalNote: "流光 GIF 仅保留封面、动态背景、标题与 RtMaga 标识。",
  flexCardResolutionLabel: "清晰度",
  flexCardSaveBtn: "保存",
  flexCardCopyBtn: "复制",
  flexCardRetryCover: "重试封面",
  flexCardExportingStatic: "正在渲染图片…",
  flexCardExportingGif: "正在编码流光 GIF…",
  flexCardSavedToast: (name) => `已保存 ${name}`,
  flexCardCopiedToast: "已复制到剪贴板",
  flexCardSharedToast: "已分享卡片",
  flexCardExportErrorToast: "导出分享卡片失败",
  flexCardChaptersUnit: "话",
  flexCardCompletedShort: "100% 已读完",
};

const FLEX_DICT_JA: FlexCardDictionary = {
  flexCardShareBtn: "共有",
  flexCardModalTitle: "フレックス共有カード",
  flexCardClose: "閉じる",
  flexCardAspectRatioLabel: "比率",
  flexCardAspectPost: "4:5 投稿",
  flexCardAspectStory: "9:16 ストーリー",
  flexCardBgModeLabel: "背景",
  flexCardBgSolid: "単色",
  flexCardBgRadiant: "ラディアント",
  flexCardColorWheelLabel: "カラー",
  flexCardLightnessLabel: "明るさ",
  flexCardPaletteSwatchesLabel: "表紙パレット",
  flexCardCoverSectionLabel: "表紙トリミング",
  flexCardUseCustomCover: "カスタム表紙",
  flexCardUploadCover: "画像を選択",
  flexCardResetCover: "リセット",
  flexCardCoverZoom: "ズーム",
  flexCardCoverPanX: "横位置",
  flexCardCoverPanY: "縦位置",
  flexCardCoverDragHint: "表紙をドラッグして位置調整",
  flexCardFieldsSectionLabel: "表示項目",
  flexCardTagsLabel: "タグ",
  flexCardStatsToggle: "読書進捗",
  flexCardStatusToggle: "連載状態",
  flexCardGroupToggle: "翻訳グループ",
  flexCardAgeRatingToggle: "年齢制限",
  flexCardDropShadowToggle: "ドロップシャドウ",
  flexCardTextScaleLabel: "文字サイズ",
  flexCardPersonalNoteLabel: "ひとこと感想",
  flexCardPersonalNotePlaceholder: "短い感想やおすすめコメントを入力…",
  flexCardNoteOverflowWarning: (over, count, max) =>
    `現在のカード領域を ${over} 文字超過（${count}/${max}）— プレビューのみ … で省略`,
  flexCardExportFormatLabel: "書き出し",
  flexCardExportStaticLabel: "静止画 PNG",
  flexCardExportGifLabel: "ラディアント GIF",
  flexCardGifRadiantOnlyHint: "背景をラディアントにするとGIF書き出しが使えます",
  flexCardGifMinimalNote: "ラディアント GIF は表紙・背景・タイトル・RtMaga ロゴのみ保持します。",
  flexCardResolutionLabel: "解像度",
  flexCardSaveBtn: "保存",
  flexCardCopyBtn: "コピー",
  flexCardRetryCover: "表紙を再読込",
  flexCardExportingStatic: "画像を生成中…",
  flexCardExportingGif: "GIF をエンコード中…",
  flexCardSavedToast: (name) => `${name} を保存しました`,
  flexCardCopiedToast: "クリップボードにコピーしました",
  flexCardSharedToast: "共有メニューを開きました",
  flexCardExportErrorToast: "カードの書き出しに失敗しました",
  flexCardChaptersUnit: "話",
  flexCardCompletedShort: "100% 読了",
};

const FLEX_DICT_RU: FlexCardDictionary = {
  flexCardShareBtn: "Поделиться",
  flexCardModalTitle: "Карточка манги",
  flexCardClose: "Закрыть",
  flexCardAspectRatioLabel: "Формат",
  flexCardAspectPost: "4:5 Пост",
  flexCardAspectStory: "9:16 Сторис",
  flexCardBgModeLabel: "Фон",
  flexCardBgSolid: "Сплошной",
  flexCardBgRadiant: "Сияние",
  flexCardColorWheelLabel: "Цвет",
  flexCardLightnessLabel: "Яркость",
  flexCardPaletteSwatchesLabel: "Палитра обложки",
  flexCardCoverSectionLabel: "Обложка",
  flexCardUseCustomCover: "Своя обложка",
  flexCardUploadCover: "Выбрать файл",
  flexCardResetCover: "Сброс",
  flexCardCoverZoom: "Масштаб",
  flexCardCoverPanX: "Сдвиг X",
  flexCardCoverPanY: "Сдвиг Y",
  flexCardCoverDragHint: "Перетащите обложку для кадрирования",
  flexCardFieldsSectionLabel: "Элементы карточки",
  flexCardTagsLabel: "Теги",
  flexCardStatsToggle: "Прогресс чтения",
  flexCardStatusToggle: "Статус",
  flexCardGroupToggle: "Команда перевода",
  flexCardAgeRatingToggle: "Возрастной рейтинг",
  flexCardDropShadowToggle: "Тени элементов",
  flexCardTextScaleLabel: "Размер текста",
  flexCardPersonalNoteLabel: "Личная заметка",
  flexCardPersonalNotePlaceholder: "Короткий отзыв или рекомендация…",
  flexCardNoteOverflowWarning: (over, count, max) =>
    `Превышение на ${over} симв. (${count}/${max}) — на карточке обрезано до …`,
  flexCardExportFormatLabel: "Экспорт",
  flexCardExportStaticLabel: "PNG",
  flexCardExportGifLabel: "GIF Сияние",
  flexCardGifRadiantOnlyHint: "Выберите фон «Сияние», чтобы экспортировать GIF",
  flexCardGifMinimalNote: "GIF сохраняет только обложку, фон, название и логотип RtMaga.",
  flexCardResolutionLabel: "Качество",
  flexCardSaveBtn: "Сохранить",
  flexCardCopyBtn: "Копировать",
  flexCardRetryCover: "Повторить",
  flexCardExportingStatic: "Рендеринг PNG…",
  flexCardExportingGif: "Кодирование GIF…",
  flexCardSavedToast: (name) => `Сохранено: ${name}`,
  flexCardCopiedToast: "Карточка скопирована в буфер обмена",
  flexCardSharedToast: "Карточка отправлена",
  flexCardExportErrorToast: "Не удалось экспортировать карточку",
  flexCardChaptersUnit: "Гл.",
  flexCardCompletedShort: "100% Прочитано",
};

const FLEX_DICT_KO: FlexCardDictionary = {
  flexCardShareBtn: "공유",
  flexCardModalTitle: "플렉스 공유 카드",
  flexCardClose: "닫기",
  flexCardAspectRatioLabel: "화면 비율",
  flexCardAspectPost: "4:5 포스트",
  flexCardAspectStory: "9:16 스토리",
  flexCardBgModeLabel: "배경",
  flexCardBgSolid: "단색",
  flexCardBgRadiant: "래디언트",
  flexCardColorWheelLabel: "색상",
  flexCardLightnessLabel: "밝기",
  flexCardPaletteSwatchesLabel: "표지 팔레트",
  flexCardCoverSectionLabel: "표지 프레이밍",
  flexCardUseCustomCover: "사용자 지정 표지",
  flexCardUploadCover: "이미지 선택",
  flexCardResetCover: "초기화",
  flexCardCoverZoom: "확대",
  flexCardCoverPanX: "가로 이동",
  flexCardCoverPanY: "세로 이동",
  flexCardCoverDragHint: "표지를 드래그해 위치 조정",
  flexCardFieldsSectionLabel: "카드 항목",
  flexCardTagsLabel: "태그",
  flexCardStatsToggle: "읽기 진행도",
  flexCardStatusToggle: "연재 상태",
  flexCardGroupToggle: "번역팀",
  flexCardAgeRatingToggle: "연령 등급",
  flexCardDropShadowToggle: "요소 그림자",
  flexCardTextScaleLabel: "글자 크기",
  flexCardPersonalNoteLabel: "개인 메모",
  flexCardPersonalNotePlaceholder: "짧은 감상이나 추천 문구를 입력하세요…",
  flexCardNoteOverflowWarning: (over, count, max) =>
    `현재 카드 공간보다 ${over}자 초과 (${count}/${max}) — 미리보기만 …로 표시`,
  flexCardExportFormatLabel: "내보내기",
  flexCardExportStaticLabel: "정적 PNG",
  flexCardExportGifLabel: "래디언트 GIF",
  flexCardGifRadiantOnlyHint: "배경을 래디언트로 바꾸면 GIF 내보내기가 활성화됩니다",
  flexCardGifMinimalNote: "래디언트 GIF는 표지, 움직이는 배경, 제목 및 RtMaga 로고만 유지합니다.",
  flexCardResolutionLabel: "해상도",
  flexCardSaveBtn: "저장",
  flexCardCopyBtn: "복사",
  flexCardRetryCover: "표지 다시 불러오기",
  flexCardExportingStatic: "이미지 렌더링 중…",
  flexCardExportingGif: "래디언트 GIF 인코딩 중…",
  flexCardSavedToast: (name) => `${name} 저장됨`,
  flexCardCopiedToast: "카드를 클립보드에 복사했습니다",
  flexCardSharedToast: "공유 시트를 열었습니다",
  flexCardExportErrorToast: "카드 내보내기에 실패했습니다",
  flexCardChaptersUnit: "화",
  flexCardCompletedShort: "100% 완독",
};

const FLEX_DICT_TH: FlexCardDictionary = {
  flexCardShareBtn: "แชร์",
  flexCardModalTitle: "การ์ดแชร์มังงะ",
  flexCardClose: "ปิด",
  flexCardAspectRatioLabel: "อัตราส่วน",
  flexCardAspectPost: "4:5 โพสต์",
  flexCardAspectStory: "9:16 สตอรี่",
  flexCardBgModeLabel: "พื้นหลัง",
  flexCardBgSolid: "สีพื้น",
  flexCardBgRadiant: "ไล่สีเรเดียนต์",
  flexCardColorWheelLabel: "สี",
  flexCardLightnessLabel: "ความสว่าง",
  flexCardPaletteSwatchesLabel: "ชุดสีจากปก",
  flexCardCoverSectionLabel: "จัดกรอบปก",
  flexCardUseCustomCover: "ใช้ปกที่กำหนดเอง",
  flexCardUploadCover: "เลือกรูปภาพ",
  flexCardResetCover: "รีเซ็ต",
  flexCardCoverZoom: "ซูม",
  flexCardCoverPanX: "เลื่อนแนวนอน",
  flexCardCoverPanY: "เลื่อนแนวตั้ง",
  flexCardCoverDragHint: "ลากที่ปกเพื่อจัดตำแหน่ง",
  flexCardFieldsSectionLabel: "รายละเอียดการ์ด",
  flexCardTagsLabel: "แท็ก",
  flexCardStatsToggle: "ความคืบหน้าการอ่าน",
  flexCardStatusToggle: "สถานะ",
  flexCardGroupToggle: "กลุ่มแปล",
  flexCardAgeRatingToggle: "เรตอายุ",
  flexCardDropShadowToggle: "เงาองค์ประกอบ",
  flexCardTextScaleLabel: "ขนาดตัวอักษร",
  flexCardPersonalNoteLabel: "โน้ตส่วนตัว",
  flexCardPersonalNotePlaceholder: "เขียนความประทับใจสั้นๆ หรือคำแนะนำ…",
  flexCardNoteOverflowWarning: (over, count, max) =>
    `เกินพื้นที่การ์ดปัจจุบัน ${over} ตัวอักษร (${count}/${max}) — ตัวอย่างจะย่อด้วย …`,
  flexCardExportFormatLabel: "ส่งออก",
  flexCardExportStaticLabel: "ภาพ PNG",
  flexCardExportGifLabel: "GIF เรเดียนต์",
  flexCardGifRadiantOnlyHint: "เปลี่ยนพื้นหลังเป็นเรเดียนต์เพื่อเปิดใช้การส่งออก GIF",
  flexCardGifMinimalNote: "GIF เรเดียนต์จะแสดงเฉพาะปก พื้นหลังเคลื่อนไหว ชื่อเรื่อง และโลโก้ RtMaga",
  flexCardResolutionLabel: "ความละเอียด",
  flexCardSaveBtn: "บันทึก",
  flexCardCopyBtn: "คัดลอก",
  flexCardRetryCover: "โหลดปกใหม่",
  flexCardExportingStatic: "กำลังเรนเดอร์ภาพ…",
  flexCardExportingGif: "กำลังเข้ารหัส GIF เรเดียนต์…",
  flexCardSavedToast: (name) => `บันทึก ${name} แล้ว`,
  flexCardCopiedToast: "คัดลอกการ์ดไปยังคลิปบอร์ดแล้ว",
  flexCardSharedToast: "แชร์การ์ดแล้ว",
  flexCardExportErrorToast: "ส่งออกการ์ดไม่สำเร็จ",
  flexCardChaptersUnit: "ตอน",
  flexCardCompletedShort: "อ่านครบ 100%",
};

export const FLEX_CARD_DICTIONARIES: Record<Language, FlexCardDictionary> = {
  en: FLEX_DICT_EN,
  vi: FLEX_DICT_VI,
  zh: FLEX_DICT_ZH,
  ja: FLEX_DICT_JA,
  ru: FLEX_DICT_RU,
  ko: FLEX_DICT_KO,
  th: FLEX_DICT_TH,
};

/**
 * Reads Flex Card i18n keys from `settingsStore.t` when wired in `i18n.ts`, falling back to
 * the matching 7-locale Flex Card dictionary seamlessly.
 */
export function resolveFlexCardStrings(
  dict: Partial<FlexCardDictionary> | null | undefined,
  lang: Language
): FlexCardDictionary {
  const base = FLEX_CARD_DICTIONARIES[lang] ?? FLEX_DICT_EN;
  if (!dict) return base;
  const out: FlexCardDictionary = { ...base };
  for (const key of Object.keys(base) as (keyof FlexCardDictionary)[]) {
    const val = dict[key];
    if (val !== undefined) {
      (out as unknown as Record<string, unknown>)[key] = val;
    }
  }
  return out;
}

export function clampNumber(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, value));
}

export function clampTextScale(scale: number): number {
  const clamped = clampNumber(scale, FLEX_TEXT_SCALE_MIN, FLEX_TEXT_SCALE_MAX);
  return Math.round(clamped * 100) / 100;
}

export function normalizeHex(raw: string, fallback = "#1b1d2e"): string {
  const cleaned = raw.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{3}$/.test(cleaned)) {
    const expanded = cleaned
      .split("")
      .map((ch) => ch + ch)
      .join("");
    return `#${expanded.toLowerCase()}`;
  }
  if (/^[0-9a-fA-F]{6}$/.test(cleaned)) {
    return `#${cleaned.toLowerCase()}`;
  }
  return fallback;
}

export function hexToRgb(hex: string): RgbColor {
  const norm = normalizeHex(hex);
  return {
    r: Number.parseInt(norm.slice(1, 3), 16),
    g: Number.parseInt(norm.slice(3, 5), 16),
    b: Number.parseInt(norm.slice(5, 7), 16),
  };
}

export function rgbToHex(r: number, g: number, b: number): string {
  const toByte = (v: number) =>
    Math.round(clampNumber(v, 0, 255))
      .toString(16)
      .padStart(2, "0");
  return `#${toByte(r)}${toByte(g)}${toByte(b)}`;
}

export function rgbToHsv(r: number, g: number, b: number): HsvColor {
  const rn = clampNumber(r, 0, 255) / 255;
  const gn = clampNumber(g, 0, 255) / 255;
  const bn = clampNumber(b, 0, 255) / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const delta = max - min;

  let h = 0;
  if (delta > 1e-6) {
    if (max === rn) {
      h = 60 * (((gn - bn) / delta) % 6);
    } else if (max === gn) {
      h = 60 * ((bn - rn) / delta + 2);
    } else {
      h = 60 * ((rn - gn) / delta + 4);
    }
  }
  if (h < 0) h += 360;
  const s = max <= 1e-6 ? 0 : delta / max;
  return { h, s, v: max };
}

export function hsvToRgb(h: number, s: number, v: number): RgbColor {
  const hn = ((h % 360) + 360) % 360;
  const sn = clampNumber(s, 0, 1);
  const vn = clampNumber(v, 0, 1);
  const c = vn * sn;
  const x = c * (1 - Math.abs(((hn / 60) % 2) - 1));
  const m = vn - c;

  let rp = 0;
  let gp = 0;
  let bp = 0;
  if (hn < 60) {
    rp = c;
    gp = x;
  } else if (hn < 120) {
    rp = x;
    gp = c;
  } else if (hn < 180) {
    gp = c;
    bp = x;
  } else if (hn < 240) {
    gp = x;
    bp = c;
  } else if (hn < 300) {
    rp = x;
    bp = c;
  } else {
    rp = c;
    bp = x;
  }

  return {
    r: Math.round((rp + m) * 255),
    g: Math.round((gp + m) * 255),
    b: Math.round((bp + m) * 255),
  };
}

export function hsvToHex(h: number, s: number, v: number): string {
  const rgb = hsvToRgb(h, s, v);
  return rgbToHex(rgb.r, rgb.g, rgb.b);
}

/**
 * Standard WCAG 2.1 relative luminance in `[0, 1]`.
 */
export function relativeLuminance(rgb: RgbColor): number {
  const toLinear = (channel: number): number => {
    const s = clampNumber(channel, 0, 255) / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return (
    0.2126 * toLinear(rgb.r) +
    0.7152 * toLinear(rgb.g) +
    0.0722 * toLinear(rgb.b)
  );
}

export function contrastRatio(lumA: number, lumB: number): number {
  const lighter = Math.max(lumA, lumB);
  const darker = Math.min(lumA, lumB);
  return (lighter + 0.05) / (darker + 0.05);
}

/**
 * Derives a multi-stop harmonious Radiant gradient from a single chosen or cover-extracted color.
 */
export function buildRadiantPaletteStops(baseHex: string): RadiantStops {
  const norm = normalizeHex(baseHex);
  const hsv = rgbToHsv(hexToRgb(norm).r, hexToRgb(norm).g, hexToRgb(norm).b);

  const primary = norm;
  const secondary = hsvToHex(
    (hsv.h + 32) % 360,
    clampNumber(hsv.s * 0.92 + 0.08, 0.14, 1),
    clampNumber(hsv.v > 0.55 ? hsv.v * 0.88 : hsv.v * 1.18 + 0.06, 0.12, 0.96)
  );
  const tertiary = hsvToHex(
    (hsv.h + 326) % 360,
    clampNumber(hsv.s * 0.86 + 0.06, 0.12, 0.95),
    clampNumber(hsv.v > 0.65 ? hsv.v * 0.82 : hsv.v * 0.72 + 0.04, 0.07, 0.92)
  );
  const orbA = hsvToHex(
    (hsv.h + 18) % 360,
    clampNumber(hsv.s * 0.95 + 0.12, 0.25, 1),
    clampNumber(hsv.v * 1.24 + 0.1, 0.35, 1)
  );
  const orbB = hsvToHex(
    (hsv.h + 312) % 360,
    clampNumber(hsv.s * 0.9 + 0.1, 0.22, 1),
    clampNumber(hsv.v * 1.12 + 0.06, 0.28, 0.98)
  );

  return { primary, secondary, tertiary, orbA, orbB };
}

/**
 * Computes WCAG relative luminance of the active background (`solid` or `radiant`) and automatically
 * switches text polarity and the Rt-Maga logo lockup between light and dark variants for maximum legibility.
 */
export function computeFlexContrastTheme(
  bgMode: FlexCardBgMode,
  baseHex: string
): FlexCardContrastTheme {
  const norm = normalizeHex(baseHex);
  let luminance: number;
  if (bgMode === "radiant") {
    const stops = buildRadiantPaletteStops(norm);
    luminance =
      relativeLuminance(hexToRgb(stops.primary)) * 0.45 +
      relativeLuminance(hexToRgb(stops.secondary)) * 0.32 +
      relativeLuminance(hexToRgb(stops.tertiary)) * 0.23;
  } else {
    luminance = relativeLuminance(hexToRgb(norm));
  }

  const darkInkLum = relativeLuminance({ r: 16, g: 17, b: 22 });
  const lightInkLum = relativeLuminance({ r: 248, g: 250, b: 252 });
  const ratioWithDark = contrastRatio(luminance, darkInkLum);
  const ratioWithLight = contrastRatio(luminance, lightInkLum);
  const isLightBackground = ratioWithDark >= ratioWithLight;

  if (isLightBackground) {
    return {
      isLightBackground: true,
      luminance,
      contrastRatio: ratioWithDark,
      logoVariant: "dark",
      textPrimary: "#101116",
      textSecondary: "rgba(16, 17, 22, 0.78)",
      textMuted: "rgba(16, 17, 22, 0.62)",
      pillBg: "rgba(16, 17, 22, 0.09)",
      pillBorder: "rgba(16, 17, 22, 0.16)",
      panelBg: "rgba(16, 17, 22, 0.07)",
      panelBorder: "rgba(16, 17, 22, 0.14)",
      cardBorder: "rgba(16, 17, 22, 0.16)",
      completedBg: "rgba(5, 150, 105, 0.16)",
      completedText: "#047857",
      logoSquircleBg: "#12131a",
      logoPaperFill: "#ffffff",
      logoInkFill: "#12131a",
      logoAccentFill: "#e11d48",
    };
  }

  return {
    isLightBackground: false,
    luminance,
    contrastRatio: ratioWithLight,
    logoVariant: "light",
    textPrimary: "#f8fafc",
    textSecondary: "rgba(248, 250, 252, 0.82)",
    textMuted: "rgba(248, 250, 252, 0.65)",
    pillBg: "rgba(255, 255, 255, 0.13)",
    pillBorder: "rgba(255, 255, 255, 0.22)",
    panelBg: "rgba(0, 0, 0, 0.24)",
    panelBorder: "rgba(255, 255, 255, 0.18)",
    cardBorder: "rgba(255, 255, 255, 0.2)",
    completedBg: "rgba(16, 185, 129, 0.24)",
    completedText: "#6ee7b7",
    logoSquircleBg: "#f8fafc",
    logoPaperFill: "#141520",
    logoInkFill: "#f8fafc",
    logoAccentFill: "#f43f5e",
  };
}

/**
 * Deterministic k-means palette extractor sampling RGBA pixels directly from the cover image.
 * Returns up to `maxSwatches` distinct dominant & vibrant hex colors for 1-tap styling.
 */
export function extractCoverPaletteFromRgba(
  rgba: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  maxSwatches = 6
): string[] {
  const totalPixels = Math.floor(Math.min(width * height, rgba.length / 4));
  if (totalPixels <= 0 || maxSwatches <= 0) {
    return ["#1b1d2e", "#3b2358", "#0f3443", "#7c2d12", "#f1f5f9"];
  }

  // Deterministic stride sampling (~600 samples max) for fast mobile/desktop execution.
  const stride = Math.max(1, Math.floor(totalPixels / 600));
  const samples: [number, number, number][] = [];
  for (let i = 0; i < totalPixels; i += stride) {
    const idx = i * 4;
    const a = rgba[idx + 3] ?? 255;
    if (a < 128) continue;
    samples.push([rgba[idx] ?? 0, rgba[idx + 1] ?? 0, rgba[idx + 2] ?? 0]);
  }
  if (samples.length === 0) {
    return ["#1b1d2e", "#3b2358", "#0f3443", "#7c2d12", "#f1f5f9"];
  }

  const k = Math.min(Math.max(maxSwatches, 3), samples.length, 8);
  const centroids: [number, number, number][] = [[...samples[0]]];

  // Deterministic farthest-point seeding (k-means++ style without RNG flakiness).
  while (centroids.length < k) {
    let bestIdx = 0;
    let bestDist = -1;
    for (let i = 0; i < samples.length; i += 1) {
      const s = samples[i];
      let minDist = Infinity;
      for (const c of centroids) {
        const dr = s[0] - c[0];
        const dg = s[1] - c[1];
        const db = s[2] - c[2];
        const d = dr * dr + dg * dg + db * db;
        if (d < minDist) minDist = d;
      }
      if (minDist > bestDist) {
        bestDist = minDist;
        bestIdx = i;
      }
    }
    if (bestDist <= 0) break;
    centroids.push([...samples[bestIdx]]);
  }

  const counts = new Int32Array(centroids.length);
  for (let iter = 0; iter < 8; iter += 1) {
    const sumR = new Float64Array(centroids.length);
    const sumG = new Float64Array(centroids.length);
    const sumB = new Float64Array(centroids.length);
    counts.fill(0);

    for (const s of samples) {
      let nearest = 0;
      let nearestDist = Infinity;
      for (let cIdx = 0; cIdx < centroids.length; cIdx += 1) {
        const c = centroids[cIdx];
        const dr = s[0] - c[0];
        const dg = s[1] - c[1];
        const db = s[2] - c[2];
        const d = dr * dr + dg * dg + db * db;
        if (d < nearestDist) {
          nearestDist = d;
          nearest = cIdx;
        }
      }
      sumR[nearest] += s[0];
      sumG[nearest] += s[1];
      sumB[nearest] += s[2];
      counts[nearest] += 1;
    }

    for (let cIdx = 0; cIdx < centroids.length; cIdx += 1) {
      if (counts[cIdx] > 0) {
        centroids[cIdx][0] = sumR[cIdx] / counts[cIdx];
        centroids[cIdx][1] = sumG[cIdx] / counts[cIdx];
        centroids[cIdx][2] = sumB[cIdx] / counts[cIdx];
      }
    }
  }

  const ranked = centroids
    .map((c, idx) => {
      const hsv = rgbToHsv(c[0], c[1], c[2]);
      const weight = counts[idx] / samples.length;
      const vibrancyBoost = hsv.s * (0.35 + 0.65 * Math.sin(hsv.v * Math.PI));
      return {
        rgb: c,
        hex: rgbToHex(c[0], c[1], c[2]),
        score: weight * 0.72 + vibrancyBoost * 0.28,
      };
    })
    .sort((a, b) => b.score - a.score);

  const unique: { rgb: [number, number, number]; hex: string }[] = [];
  for (const item of ranked) {
    const tooClose = unique.some((existing) => {
      const dr = existing.rgb[0] - item.rgb[0];
      const dg = existing.rgb[1] - item.rgb[1];
      const db = existing.rgb[2] - item.rgb[2];
      return dr * dr + dg * dg + db * db < 780;
    });
    if (!tooClose) {
      unique.push({ rgb: item.rgb, hex: item.hex });
      if (unique.length >= maxSwatches) break;
    }
  }

  return unique.length > 0 ? unique.map((u) => u.hex) : ["#1b1d2e"];
}

export function hasValidAgeRating(ageRating: string | null | undefined): boolean {
  return typeof ageRating === "string" && ageRating.trim().length > 0;
}

export function inferScanlationGroup(
  mangaGroup: string | null | undefined,
  chapters: readonly { scanlationGroup?: string | null }[] = []
): string | null {
  const direct = mangaGroup?.trim();
  if (direct) return direct;
  const counts = new Map<string, { label: string; count: number }>();
  for (const ch of chapters) {
    const raw = ch.scanlationGroup?.trim();
    if (!raw) continue;
    const key = raw.toLowerCase();
    const existing = counts.get(key);
    if (existing) {
      existing.count += 1;
    } else {
      counts.set(key, { label: raw, count: 1 });
    }
  }
  let best: { label: string; count: number } | null = null;
  for (const entry of counts.values()) {
    if (!best || entry.count > best.count) {
      best = entry;
    }
  }
  return best?.label ?? null;
}

export function isReadingCompleted(chaptersRead: number, totalChapters: number): boolean {
  return totalChapters > 0 && chaptersRead >= totalChapters;
}

export function computeReadingPercent(chaptersRead: number, totalChapters: number): number {
  if (totalChapters <= 0) return 0;
  return Math.round(clampNumber((chaptersRead / totalChapters) * 100, 0, 100));
}

/**
 * Computes the dynamic personal note character budget strictly clamped to `[150, 200]` based on
 * remaining card space (aspect ratio, active metadata fields, selected tags, and text scale).
 */
export function computePersonalNoteBudget(input: FlexCardNoteBudgetInput): number {
  const scale = clampTextScale(input.textScale);
  let budget = input.aspectRatio === "9:16" ? 200 : 186;

  if (input.titleLength > 26) {
    budget -= 6;
  }

  const tagCount = Math.max(0, input.selectedTagCount);
  if (tagCount >= 7) {
    budget -= 16;
  } else if (tagCount >= 4) {
    budget -= 10;
  } else if (tagCount >= 1) {
    budget -= 5;
  }

  if (input.showChapterStats) budget -= 5;
  if (input.showStatus && input.hasStatus) budget -= 3;
  if (input.showScanlationGroup && input.hasScanlationGroup) budget -= 4;
  if (input.showAgeRating && input.hasAgeRating) budget -= 3;

  // Text scale 0.85 (+8) .. 1.00 (0) .. 1.25 (-22)
  if (scale < 1) {
    budget += Math.round(((1 - scale) / (1 - FLEX_TEXT_SCALE_MIN)) * 8);
  } else if (scale > 1) {
    budget -= Math.round(((scale - 1) / (FLEX_TEXT_SCALE_MAX - 1)) * 22);
  }

  return Math.round(clampNumber(budget, FLEX_NOTE_BUDGET_MIN, FLEX_NOTE_BUDGET_MAX));
}

/**
 * Evaluates overflow against the dynamic character budget without EVER mutating `rawText`.
 * Only `displayedText` is truncated with `...` when `charCount > budget`.
 */
export function formatPersonalNotePreview(
  rawText: string,
  budget: number
): FlexCardNotePreview {
  const clampedBudget = Math.round(
    clampNumber(budget, FLEX_NOTE_BUDGET_MIN, FLEX_NOTE_BUDGET_MAX)
  );
  const chars = Array.from(rawText);
  const charCount = chars.length;

  if (charCount <= clampedBudget) {
    return {
      rawText,
      displayedText: rawText,
      charCount,
      budget: clampedBudget,
      isOverflowing: false,
      overflowChars: 0,
    };
  }

  const sliceLen = Math.max(0, clampedBudget - 3);
  const truncated = `${chars.slice(0, sliceLen).join("").trimEnd()}...`;
  return {
    rawText,
    displayedText: truncated,
    charCount,
    budget: clampedBudget,
    isOverflowing: true,
    overflowChars: charCount - clampedBudget,
  };
}

export function canExportRadiantGif(bgMode: FlexCardBgMode): boolean {
  return bgMode === "radiant";
}

/**
 * Resolves the exact render payload for either Static PNG export or Radiant GIF export.
 *
 * Enforces:
 * - Anti-crop Rt-Maga branding is ALWAYS visible and anchored beneath the title.
 * - Age rating is strictly omitted whenever source metadata provides no age rating.
 * - Radiant GIF strictly strips tags, stats, review, age rating, and all extra metadata.
 */
export function resolveFlexCardRenderState(
  state: FlexCardComposerState,
  target: "static" | "radiant_gif"
): FlexCardResolvedRenderState {
  if (target === "radiant_gif" && !canExportRadiantGif(state.bgMode)) {
    throw new Error("Radiant GIF export is only available when Radiant background mode is active.");
  }

  const bgColor = normalizeHex(state.bgColor);
  const bgMode: FlexCardBgMode = target === "radiant_gif" ? "radiant" : state.bgMode;
  const radiantStops = buildRadiantPaletteStops(bgColor);
  const contrast = computeFlexContrastTheme(bgMode, bgColor);
  const textScale = clampTextScale(state.textScale);
  const title = state.title.trim() || "Untitled Manga";
  const coverTransform: FlexCardCoverTransform = {
    zoom: clampNumber(state.coverTransform.zoom, 1, 2.5),
    panX: clampNumber(state.coverTransform.panX, -1, 1),
    panY: clampNumber(state.coverTransform.panY, -1, 1),
  };

  if (target === "radiant_gif") {
    return {
      target: "radiant_gif",
      aspectRatio: state.aspectRatio,
      bgMode: "radiant",
      bgColor,
      radiantStops,
      contrast,
      textScale,
      dropShadowsEnabled: state.dropShadowsEnabled,
      title,
      includeCover: true,
      includeTitle: true,
      includeBrandLockup: true,
      brandAnchor: "beneath_title",
      includeAnimatedRadiantBg: true,
      bakeChromaticAberration: false,
      selectedTags: [],
      showChapterStats: false,
      totalChapters: 0,
      chaptersRead: 0,
      isReadingCompleted: false,
      readingPercent: 0,
      status: null,
      scanlationGroup: null,
      ageRating: null,
      personalNoteDisplayed: "",
      coverTransform,
    };
  }

  const validAgeRating = hasValidAgeRating(state.ageRating) ? state.ageRating!.trim() : null;
  const validStatus = state.status?.trim() ? state.status.trim() : null;
  const validGroup = state.scanlationGroup?.trim() ? state.scanlationGroup.trim() : null;
  const cleanTags = state.selectedTags
    .map((t) => t.trim())
    .filter((t) => t.length > 0)
    .slice(0, 8);

  const budget = computePersonalNoteBudget({
    aspectRatio: state.aspectRatio,
    textScale,
    titleLength: Array.from(title).length,
    selectedTagCount: cleanTags.length,
    showChapterStats: state.showChapterStats,
    showStatus: state.showStatus,
    hasStatus: validStatus !== null,
    showScanlationGroup: state.showScanlationGroup,
    hasScanlationGroup: validGroup !== null,
    showAgeRating: state.showAgeRating,
    hasAgeRating: validAgeRating !== null,
  });

  const trimmedNote = state.personalNote.trim();
  const notePreview = formatPersonalNotePreview(trimmedNote, budget);

  return {
    target: "static",
    aspectRatio: state.aspectRatio,
    bgMode,
    bgColor,
    radiantStops,
    contrast,
    textScale,
    dropShadowsEnabled: state.dropShadowsEnabled,
    title,
    includeCover: true,
    includeTitle: true,
    includeBrandLockup: true,
    brandAnchor: "beneath_title",
    includeAnimatedRadiantBg: bgMode === "radiant",
    bakeChromaticAberration: true,
    selectedTags: cleanTags,
    showChapterStats: state.showChapterStats,
    totalChapters: Math.max(0, Math.floor(state.totalChapters)),
    chaptersRead: Math.max(0, Math.floor(state.chaptersRead)),
    isReadingCompleted: isReadingCompleted(state.chaptersRead, state.totalChapters),
    readingPercent: computeReadingPercent(state.chaptersRead, state.totalChapters),
    status: state.showStatus ? validStatus : null,
    scanlationGroup: state.showScanlationGroup ? validGroup : null,
    ageRating: state.showAgeRating && validAgeRating !== null ? validAgeRating : null,
    personalNoteDisplayed:
      state.showPersonalNote && trimmedNote.length > 0 ? notePreview.displayedText : "",
    coverTransform,
  };
}

export function resolveStaticDimensions(
  aspectRatio: FlexCardAspectRatio,
  preset: FlexCardStaticPreset
): { width: number; height: number } {
  const shortEdge =
    preset === "720p" ? 720 : preset === "1080p" ? 1080 : preset === "2K" ? 1440 : 2160;
  const height =
    aspectRatio === "4:5"
      ? Math.round((shortEdge * 5) / 4)
      : Math.round((shortEdge * 16) / 9);
  return { width: shortEdge, height: height % 2 === 0 ? height : height + 1 };
}

export function resolveGifDimensions(
  aspectRatio: FlexCardAspectRatio,
  preset: FlexCardGifPreset
): { width: number; height: number } {
  const shortEdge = preset === "360p" ? 360 : 480;
  const rawHeight =
    aspectRatio === "4:5"
      ? Math.round((shortEdge * 5) / 4)
      : Math.round((shortEdge * 16) / 9);
  const evenHeight = rawHeight % 2 === 0 ? rawHeight : rawHeight + 1;
  return { width: shortEdge, height: evenHeight };
}

/**
 * Computes deterministic card layout metrics.
 *
 * Typography-only invariant: `cardRadius`, `padX`, `padY`, `coverRect`, `brandIconSize`,
 * `brandFontSize`, and `brandLockupHeight` are strictly LOCKED and NEVER vary with `textScale`.
 * Only `titleFontSize`, `titleLineHeight`, `metaFontSize`, `tagFontSize`, and `noteFontSize` scale.
 */
export function computeFlexCardLayout(
  width: number,
  height: number,
  aspectRatio: FlexCardAspectRatio,
  textScale: number,
  isRadiantGif = false
): FlexCardLayoutMetrics {
  const scale = clampTextScale(textScale);
  const padX = Math.round(width * 0.075);
  const padY = Math.round(height * (aspectRatio === "9:16" ? 0.052 : 0.056));
  const cardRadius = Math.round(width * 0.068);

  const coverHeightFraction = isRadiantGif
    ? aspectRatio === "9:16"
      ? 0.52
      : 0.56
    : aspectRatio === "9:16"
      ? 0.39
      : 0.41;
  const coverHeight = Math.round(height * coverHeightFraction);
  const coverWidth = Math.min(
    Math.round(coverHeight * 0.72),
    width - padX * 2
  );
  const coverX = Math.round((width - coverWidth) / 2);
  const coverY = isRadiantGif
    ? Math.round(height * (aspectRatio === "9:16" ? 0.13 : 0.1))
    : padY;
  const coverRadius = Math.round(width * 0.036);

  const baseTitleFontSize = width * (aspectRatio === "9:16" ? 0.064 : 0.062);
  const titleFontSize = baseTitleFontSize * scale;
  const titleLineHeight = titleFontSize * 1.18;

  // Anti-crop branding strictly locked at ~1/3 of BASE manga title size (NOT scaled by textScale).
  const brandFontSize = baseTitleFontSize / 3;
  const brandIconSize = baseTitleFontSize * 0.36;
  const brandLockupHeight = brandIconSize;
  const brandGapFromTitle = Math.round(baseTitleFontSize * 0.28);

  const baseMetaFontSize = width * 0.029;
  const baseTagFontSize = width * 0.0265;
  const baseNoteFontSize = width * 0.0305;

  return {
    width,
    height,
    cardRadius,
    padX,
    padY,
    coverRect: {
      x: coverX,
      y: coverY,
      width: coverWidth,
      height: coverHeight,
      radius: coverRadius,
    },
    baseTitleFontSize,
    titleFontSize,
    titleLineHeight,
    brandIconSize,
    brandFontSize,
    brandLockupHeight,
    brandGapFromTitle,
    brandAnchor: "beneath_title",
    metaFontSize: baseMetaFontSize * scale,
    tagFontSize: baseTagFontSize * scale,
    noteFontSize: baseNoteFontSize * scale,
    sectionGap: Math.round(height * (aspectRatio === "9:16" ? 0.018 : 0.019)),
  };
}

/**
 * Computes source crop rectangle (`object-fit: cover` + zoom + panX/panY) so DOM preview and
 * Canvas2D/OffscreenCanvas export match frame-for-frame.
 */
export function computeCoverCropRect(
  imgWidth: number,
  imgHeight: number,
  boxWidth: number,
  boxHeight: number,
  transform: FlexCardCoverTransform
): { sx: number; sy: number; sw: number; sh: number } {
  const safeImgW = Math.max(1, imgWidth);
  const safeImgH = Math.max(1, imgHeight);
  const boxRatio = Math.max(0.01, boxWidth / Math.max(1, boxHeight));
  const imgRatio = safeImgW / safeImgH;
  const zoom = clampNumber(transform.zoom, 1, 2.5);
  const panX = clampNumber(transform.panX, -1, 1);
  const panY = clampNumber(transform.panY, -1, 1);

  let baseW = safeImgW;
  let baseH = safeImgH;
  if (imgRatio > boxRatio) {
    baseW = safeImgH * boxRatio;
  } else {
    baseH = safeImgW / boxRatio;
  }

  const sw = baseW / zoom;
  const sh = baseH / zoom;
  const maxOffsetX = Math.max(0, (safeImgW - sw) / 2);
  const maxOffsetY = Math.max(0, (safeImgH - sh) / 2);
  const sx = (safeImgW - sw) / 2 - panX * maxOffsetX;
  const sy = (safeImgH - sh) / 2 - panY * maxOffsetY;

  return {
    sx: clampNumber(sx, 0, Math.max(0, safeImgW - sw)),
    sy: clampNumber(sy, 0, Math.max(0, safeImgH - sh)),
    sw,
    sh,
  };
}

export function buildFlexCardFilename(
  title: string,
  format: FlexCardExportFormat
): string {
  const slug = title
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^A-Za-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 40)
    .toLowerCase();
  const base = slug || "manga";
  return `rtmaga_${base}_flex.${format}`;
}

export const GIF_BINARY_HEADER_BYTES = 16;

export interface AllocatedGifBinaryEnvelope {
  buffer: ArrayBuffer;
  envelope: Uint8Array<ArrayBuffer>;
  frameOffset: number;
  frameByteLen: number;
}

/**
 * Allocates a single pre-sized binary Radiant GIF envelope (`16-byte LE header + RGBA frames`)
 * so callers can stream rendered `ImageData` frames directly into the transferable `ArrayBuffer`
 * without allocating a duplicate intermediate frame buffer (halving peak RAM on low-RAM devices).
 */
export function allocateGifBinaryEnvelope(
  width: number,
  height: number,
  frameCount: number,
  delayMs: number
): AllocatedGifBinaryEnvelope {
  const safeW = Math.max(1, Math.floor(width)) >>> 0;
  const safeH = Math.max(1, Math.floor(height)) >>> 0;
  const safeFrames = Math.max(1, Math.floor(frameCount)) >>> 0;
  const safeDelay = Math.max(1, Math.floor(delayMs)) >>> 0;
  const frameByteLen = safeW * safeH * 4;
  const buffer = new ArrayBuffer(GIF_BINARY_HEADER_BYTES + frameByteLen * safeFrames);
  const envelope = new Uint8Array(buffer);
  const view = new DataView(buffer);
  view.setUint32(0, safeW, true);
  view.setUint32(4, safeH, true);
  view.setUint32(8, safeFrames, true);
  view.setUint32(12, safeDelay, true);
  return {
    buffer,
    envelope,
    frameOffset: GIF_BINARY_HEADER_BYTES,
    frameByteLen,
  };
}

/**
 * Packs raw RGBA Radiant GIF frames with the 16-byte little-endian header expected by Rust's
 * `export_flex_card_gif` binary IPC endpoint.
 */
export function packGifBinaryEnvelope(
  width: number,
  height: number,
  frameCount: number,
  delayMs: number,
  rgbaFrames: Uint8Array
): Uint8Array<ArrayBuffer> {
  const buffer = new ArrayBuffer(GIF_BINARY_HEADER_BYTES + rgbaFrames.byteLength);
  const out = new Uint8Array(buffer);
  const view = new DataView(buffer);
  view.setUint32(0, width >>> 0, true);
  view.setUint32(4, height >>> 0, true);
  view.setUint32(8, frameCount >>> 0, true);
  view.setUint32(12, delayMs >>> 0, true);
  out.set(rgbaFrames, GIF_BINARY_HEADER_BYTES);
  return out;
}

/**
 * Packs PNG/GIF media bytes with a length-prefixed UTF-8 JSON metadata header expected by Rust's
 * `save_flex_card_media` and `copy_flex_card_to_clipboard` binary IPC endpoints.
 */
export function packMediaBinaryEnvelope(
  fileName: string,
  mimeType: "image/png" | "image/gif",
  mediaBytes: Uint8Array
): Uint8Array<ArrayBuffer> {
  const metaJson = JSON.stringify({ fileName, mimeType });
  const metaBytes = new TextEncoder().encode(metaJson);
  const buffer = new ArrayBuffer(4 + metaBytes.byteLength + mediaBytes.byteLength);
  const out = new Uint8Array(buffer);
  const view = new DataView(buffer);
  view.setUint32(0, metaBytes.byteLength >>> 0, true);
  out.set(metaBytes, 4);
  out.set(mediaBytes, 4 + metaBytes.byteLength);
  return out;
}

// ---------------------------------------------------------------------------
// Canvas2D / OffscreenCanvas Hybrid Renderer (used by flexCardWorker.ts and
// main-thread fallback when OffscreenCanvas is unavailable).
// ---------------------------------------------------------------------------

type FlexCanvasContext = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
export type FlexCoverDrawable = ImageBitmap | HTMLImageElement | null;

const FONT_STACK =
  'system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, "Noto Sans", sans-serif';

function traceRoundedRect(
  ctx: FlexCanvasContext,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.lineTo(x + w - radius, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + radius);
  ctx.lineTo(x + w, y + h - radius);
  ctx.quadraticCurveTo(x + w, y + h, x + w - radius, y + h);
  ctx.lineTo(x + radius, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - radius);
  ctx.lineTo(x, y + radius);
  ctx.quadraticCurveTo(x, y, x + radius, y);
  ctx.closePath();
}

function hexWithAlpha(hex: string, alpha: number): string {
  const { r, g, b } = hexToRgb(hex);
  return `rgba(${r}, ${g}, ${b}, ${clampNumber(alpha, 0, 1).toFixed(3)})`;
}

function wrapTextLines(
  ctx: FlexCanvasContext,
  text: string,
  maxWidth: number,
  maxLines: number
): string[] {
  const clean = text.replace(/\s+/g, " ").trim();
  if (!clean) return [];

  const words = clean.split(" ");
  const lines: string[] = [];
  let current = "";

  const truncateLineWithEllipsis = (line: string): string => {
    const chars = Array.from(line);
    while (chars.length > 0 && ctx.measureText(`${chars.join("")}...`).width > maxWidth) {
      chars.pop();
    }
    return `${chars.join("").trimEnd()}...`;
  };

  for (let i = 0; i < words.length; i += 1) {
    const word = words[i];
    const candidate = current ? `${current} ${word}` : word;
    if (ctx.measureText(candidate).width <= maxWidth) {
      current = candidate;
      continue;
    }

    if (!current) {
      // Single long word (e.g., CJK or unbroken token): break by code points.
      const chars = Array.from(word);
      let chunk = "";
      for (const ch of chars) {
        if (ctx.measureText(chunk + ch).width > maxWidth && chunk) {
          lines.push(chunk);
          if (lines.length >= maxLines) {
            lines[maxLines - 1] = truncateLineWithEllipsis(lines[maxLines - 1]);
            return lines;
          }
          chunk = ch;
        } else {
          chunk += ch;
        }
      }
      current = chunk;
    } else {
      lines.push(current);
      if (lines.length >= maxLines) {
        lines[maxLines - 1] = truncateLineWithEllipsis(lines[maxLines - 1]);
        return lines;
      }
      current = word;
    }
  }

  if (current) {
    if (lines.length >= maxLines) {
      lines[maxLines - 1] = truncateLineWithEllipsis(lines[maxLines - 1]);
    } else if (ctx.measureText(current).width > maxWidth) {
      lines.push(truncateLineWithEllipsis(current));
    } else {
      lines.push(current);
    }
  }

  return lines.slice(0, maxLines);
}

function drawRtMagaBrandMark(
  ctx: FlexCanvasContext,
  x: number,
  y: number,
  size: number,
  contrast: FlexCardContrastTheme
): void {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(size / 100, size / 100);

  // Squircle container
  traceRoundedRect(ctx, 3, 3, 94, 94, 24);
  ctx.fillStyle = contrast.logoSquircleBg;
  ctx.fill();

  // Subtle rim
  traceRoundedRect(ctx, 4.25, 4.25, 91.5, 91.5, 22.75);
  ctx.strokeStyle = contrast.isLightBackground
    ? "rgba(255, 255, 255, 0.2)"
    : "rgba(15, 23, 42, 0.2)";
  ctx.lineWidth = 2;
  ctx.stroke();

  // Open-book paper shell (exact RtMagaLogo.svelte geometry)
  ctx.beginPath();
  ctx.moveTo(21, 31.8);
  ctx.bezierCurveTo(21, 28.4, 24.7, 26.4, 27.6, 28.2);
  ctx.lineTo(50, 41.8);
  ctx.lineTo(72.4, 28.2);
  ctx.bezierCurveTo(75.3, 26.4, 79, 28.4, 79, 31.8);
  ctx.lineTo(79, 61.2);
  ctx.bezierCurveTo(79, 61.9, 78.5, 62.5, 77.8, 62.7);
  ctx.bezierCurveTo(69.1, 64.9, 60.4, 68.7, 52.8, 73.7);
  ctx.lineTo(52.8, 53.6);
  ctx.lineTo(50, 51.9);
  ctx.lineTo(47.2, 53.6);
  ctx.lineTo(47.2, 73.7);
  ctx.bezierCurveTo(39.6, 68.7, 30.9, 64.9, 22.2, 62.7);
  ctx.bezierCurveTo(21.5, 62.5, 21, 61.9, 21, 61.2);
  ctx.closePath();
  ctx.fillStyle = contrast.logoPaperFill;
  ctx.fill();

  // Central spine ink cut
  ctx.beginPath();
  ctx.moveTo(49.5, 52.7);
  ctx.lineTo(75.6, 37.6);
  ctx.lineTo(75.6, 41.5);
  ctx.lineTo(53.4, 54.4);
  ctx.lineTo(53.4, 73.7);
  ctx.lineTo(49.5, 73.7);
  ctx.closePath();
  ctx.fillStyle = contrast.logoInkFill;
  ctx.fill();

  // Dynamic accent right page panel
  ctx.beginPath();
  ctx.moveTo(53.4, 54.4);
  ctx.lineTo(75.6, 41.5);
  ctx.lineTo(75.6, 60.2);
  ctx.bezierCurveTo(68.1, 62.5, 60.6, 66.2, 53.4, 70.9);
  ctx.closePath();
  ctx.fillStyle = contrast.logoAccentFill;
  ctx.fill();

  ctx.restore();
}

function drawPill(
  ctx: FlexCanvasContext,
  x: number,
  y: number,
  w: number,
  h: number,
  text: string,
  opts: {
    bg: string;
    border: string;
    color: string;
    font: string;
    shadow: boolean;
    cardWidth: number;
  }
): void {
  ctx.save();
  if (opts.shadow) {
    ctx.shadowColor = FIXED_DROP_SHADOW_PRESET.elementColor;
    ctx.shadowBlur = opts.cardWidth * FIXED_DROP_SHADOW_PRESET.elementBlurRatio;
    ctx.shadowOffsetY = opts.cardWidth * FIXED_DROP_SHADOW_PRESET.elementOffsetYRatio;
  }
  traceRoundedRect(ctx, x, y, w, h, h / 2);
  ctx.fillStyle = opts.bg;
  ctx.fill();
  ctx.shadowColor = "transparent";
  ctx.shadowBlur = 0;
  ctx.shadowOffsetY = 0;

  ctx.strokeStyle = opts.border;
  ctx.lineWidth = Math.max(1, opts.cardWidth * 0.0014);
  ctx.stroke();

  ctx.font = opts.font;
  ctx.fillStyle = opts.color;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, x + w / 2, y + h / 2 + opts.cardWidth * 0.0005);
  ctx.restore();
}

/**
 * Applies a subtle optical RGB chromatic aberration fringe strictly along the outer card edge
 * bands using GPU-composited strokes (zero synchronous `getImageData`/`putImageData` stalls
 * even on 4K exports), leaving the center artwork and typography sharp.
 */
function bakeEdgeChromaticAberration(
  ctx: FlexCanvasContext,
  width: number,
  height: number
): void {
  const shift = Math.max(1.5, Math.min(6, width * 0.0028));
  const strokeW = Math.max(2, width * 0.0055);
  const radius = Math.round(width * 0.068);

  ctx.save();
  ctx.globalCompositeOperation = "screen";
  ctx.lineWidth = strokeW;

  // Red channel shifted right/down along outer bezel
  traceRoundedRect(
    ctx,
    shift * 1.4,
    shift * 0.7,
    Math.max(1, width - shift * 2.1),
    Math.max(1, height - shift * 1.4),
    Math.max(0, radius - shift)
  );
  ctx.strokeStyle = "rgba(255, 64, 96, 0.24)";
  ctx.stroke();

  // Blue/cyan channel shifted left/up along outer bezel
  traceRoundedRect(
    ctx,
    shift * 0.5,
    shift * 0.5,
    Math.max(1, width - shift * 2.1),
    Math.max(1, height - shift * 1.4),
    Math.max(0, radius - shift)
  );
  ctx.strokeStyle = "rgba(56, 189, 248, 0.24)";
  ctx.stroke();

  ctx.restore();
}

/**
 * Renders a complete Flex Share Card (Static PNG or Radiant GIF frame) onto a 2D canvas context.
 *
 * @param radiantPhaseRadians Seamless periodic angle in `[0, 2π)` for Radiant GIF animation.
 */
export function renderFlexCardToContext(
  ctx: FlexCanvasContext,
  coverImage: FlexCoverDrawable,
  payload: FlexCardRenderPayload,
  radiantPhaseRadians = 0
): void {
  const { resolved, width, height, labels } = payload;
  const isGif = resolved.target === "radiant_gif";
  const layout = computeFlexCardLayout(
    width,
    height,
    resolved.aspectRatio,
    resolved.textScale,
    isGif
  );
  const { contrast, radiantStops } = resolved;

  ctx.clearRect(0, 0, width, height);
  ctx.save();

  // 1. Rounded card container clip
  traceRoundedRect(ctx, 0, 0, width, height, layout.cardRadius);
  ctx.clip();

  // 2. Background fill (Solid or Animated Radiant multi-stop gradient + orbiting luminous orbs)
  if (resolved.bgMode === "solid") {
    ctx.fillStyle = resolved.bgColor;
    ctx.fillRect(0, 0, width, height);
  } else {
    const angle = radiantPhaseRadians;
    const dx = Math.cos(angle) * width * 0.24;
    const dy = Math.sin(angle) * height * 0.18;
    const grad = ctx.createLinearGradient(
      width * 0.12 + dx,
      0,
      width * 0.88 - dx,
      height + dy * 0.5
    );
    grad.addColorStop(0, radiantStops.primary);
    grad.addColorStop(0.52, radiantStops.secondary);
    grad.addColorStop(1, radiantStops.tertiary);
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, width, height);

    // Seamless periodic radial blooms (`cos/sin` close exactly at 2π)
    const orb1X = width * (0.26 + 0.16 * Math.cos(angle));
    const orb1Y = height * (0.24 + 0.12 * Math.sin(angle));
    const orb1 = ctx.createRadialGradient(orb1X, orb1Y, 0, orb1X, orb1Y, width * 0.72);
    orb1.addColorStop(0, hexWithAlpha(radiantStops.orbA, 0.52));
    orb1.addColorStop(0.55, hexWithAlpha(radiantStops.orbA, 0.16));
    orb1.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = orb1;
    ctx.fillRect(0, 0, width, height);

    const orb2X = width * (0.76 - 0.18 * Math.cos(angle + Math.PI * 0.35));
    const orb2Y = height * (0.74 - 0.14 * Math.sin(angle + Math.PI * 0.35));
    const orb2 = ctx.createRadialGradient(orb2X, orb2Y, 0, orb2X, orb2Y, width * 0.76);
    orb2.addColorStop(0, hexWithAlpha(radiantStops.orbB, 0.48));
    orb2.addColorStop(0.55, hexWithAlpha(radiantStops.orbB, 0.14));
    orb2.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = orb2;
    ctx.fillRect(0, 0, width, height);
  }

  // Subtle top highlight glaze
  const sheen = ctx.createLinearGradient(0, 0, 0, height * 0.35);
  sheen.addColorStop(
    0,
    contrast.isLightBackground ? "rgba(255,255,255,0.28)" : "rgba(255,255,255,0.12)"
  );
  sheen.addColorStop(1, "rgba(255,255,255,0)");
  ctx.fillStyle = sheen;
  ctx.fillRect(0, 0, width, height * 0.35);

  // 3. Cover Image with optional fixed drop shadow & pan/zoom framing
  const { coverRect } = layout;
  if (resolved.dropShadowsEnabled) {
    ctx.save();
    traceRoundedRect(
      ctx,
      coverRect.x,
      coverRect.y,
      coverRect.width,
      coverRect.height,
      coverRect.radius
    );
    ctx.shadowColor = FIXED_DROP_SHADOW_PRESET.coverColor;
    ctx.shadowBlur = width * FIXED_DROP_SHADOW_PRESET.coverBlurRatio;
    ctx.shadowOffsetY = width * FIXED_DROP_SHADOW_PRESET.coverOffsetYRatio;
    ctx.fillStyle = contrast.isLightBackground
      ? "rgba(16, 17, 22, 0.12)"
      : "rgba(0, 0, 0, 0.45)";
    ctx.fill();
    ctx.restore();
  }

  ctx.save();
  traceRoundedRect(
    ctx,
    coverRect.x,
    coverRect.y,
    coverRect.width,
    coverRect.height,
    coverRect.radius
  );
  ctx.clip();

  if (coverImage) {
    const srcW = "naturalWidth" in coverImage ? coverImage.naturalWidth : coverImage.width;
    const srcH = "naturalHeight" in coverImage ? coverImage.naturalHeight : coverImage.height;
    const crop = computeCoverCropRect(
      srcW,
      srcH,
      coverRect.width,
      coverRect.height,
      resolved.coverTransform
    );
    ctx.drawImage(
      coverImage,
      crop.sx,
      crop.sy,
      crop.sw,
      crop.sh,
      coverRect.x,
      coverRect.y,
      coverRect.width,
      coverRect.height
    );
  } else {
    ctx.fillStyle = contrast.panelBg;
    ctx.fillRect(coverRect.x, coverRect.y, coverRect.width, coverRect.height);
  }
  ctx.restore();

  // Crisp cover rim (plus subtle baked chromatic rim on static export)
  if (resolved.bakeChromaticAberration) {
    const rimDx = Math.max(1, width * 0.0016);
    ctx.save();
    ctx.lineWidth = Math.max(1, width * 0.002);
    traceRoundedRect(
      ctx,
      coverRect.x - rimDx,
      coverRect.y,
      coverRect.width,
      coverRect.height,
      coverRect.radius
    );
    ctx.strokeStyle = "rgba(56, 189, 248, 0.30)";
    ctx.stroke();

    traceRoundedRect(
      ctx,
      coverRect.x + rimDx,
      coverRect.y,
      coverRect.width,
      coverRect.height,
      coverRect.radius
    );
    ctx.strokeStyle = "rgba(244, 63, 94, 0.30)";
    ctx.stroke();
    ctx.restore();
  }

  ctx.save();
  traceRoundedRect(
    ctx,
    coverRect.x,
    coverRect.y,
    coverRect.width,
    coverRect.height,
    coverRect.radius
  );
  ctx.strokeStyle = contrast.cardBorder;
  ctx.lineWidth = Math.max(1, width * 0.0022);
  ctx.stroke();
  ctx.restore();

  // 4. Manga Title (2 lines max, scaled by textScale)
  const contentMaxWidth = width - layout.padX * 2;
  let cursorY = coverRect.y + coverRect.height + Math.round(height * (isGif ? 0.042 : 0.028));

  ctx.save();
  ctx.font = `800 ${layout.titleFontSize.toFixed(2)}px ${FONT_STACK}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  const titleLines = wrapTextLines(ctx, resolved.title, contentMaxWidth, 2);
  const centerX = width / 2;
  const chromaDx = resolved.bakeChromaticAberration ? Math.max(1, width * 0.0019) : 0;

  for (const line of titleLines) {
    if (resolved.bakeChromaticAberration) {
      ctx.fillStyle = "rgba(56, 189, 248, 0.34)";
      ctx.fillText(line, centerX - chromaDx, cursorY);
      ctx.fillStyle = "rgba(244, 63, 94, 0.34)";
      ctx.fillText(line, centerX + chromaDx, cursorY);
    }

    if (resolved.dropShadowsEnabled) {
      ctx.shadowColor = contrast.isLightBackground
        ? FIXED_DROP_SHADOW_PRESET.textColorLightBg
        : FIXED_DROP_SHADOW_PRESET.textColorDarkBg;
      ctx.shadowBlur = width * FIXED_DROP_SHADOW_PRESET.textBlurRatio;
      ctx.shadowOffsetY = width * FIXED_DROP_SHADOW_PRESET.textOffsetYRatio;
    }
    ctx.fillStyle = contrast.textPrimary;
    ctx.fillText(line, centerX, cursorY);
    ctx.shadowColor = "transparent";
    ctx.shadowBlur = 0;
    ctx.shadowOffsetY = 0;
    cursorY += layout.titleLineHeight;
  }
  ctx.restore();

  // 5. Anti-Crop Rt-Maga Branding Lockup (ALWAYS visible, ~1/3 base title size, anchored DIRECTLY BENEATH title)
  const brandY = cursorY + layout.brandGapFromTitle;
  ctx.save();
  ctx.font = `700 ${layout.brandFontSize.toFixed(2)}px ${FONT_STACK}`;
  const brandText = "Rt-Maga";
  const brandTextW = ctx.measureText(brandText).width;
  const brandGap = layout.brandIconSize * 0.34;
  const totalBrandW = layout.brandIconSize + brandGap + brandTextW;
  const brandStartX = centerX - totalBrandW / 2;

  drawRtMagaBrandMark(ctx, brandStartX, brandY, layout.brandIconSize, contrast);

  ctx.fillStyle = contrast.textSecondary;
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  ctx.fillText(
    brandText,
    brandStartX + layout.brandIconSize + brandGap,
    brandY + layout.brandLockupHeight / 2
  );
  ctx.restore();

  cursorY = brandY + layout.brandLockupHeight + layout.sectionGap;

  // 6. Static-only metadata sections (STRICTLY omitted in Radiant GIF mode)
  if (!isGif) {
    // 6a. Stats / Status / Scanlation Group / Age Rating badges
    interface MetaBadge {
      label: string;
      bg: string;
      border: string;
      color: string;
    }
    const badges: MetaBadge[] = [];

    if (resolved.showChapterStats) {
      const chText =
        resolved.totalChapters > 0
          ? `${resolved.chaptersRead}/${resolved.totalChapters} ${labels.chaptersShort}`
          : `${resolved.chaptersRead} ${labels.chaptersShort}`;
      badges.push({
        label: chText,
        bg: contrast.pillBg,
        border: contrast.pillBorder,
        color: contrast.textPrimary,
      });
      if (resolved.isReadingCompleted) {
        badges.push({
          label: labels.completedBadge,
          bg: contrast.completedBg,
          border: contrast.completedText,
          color: contrast.completedText,
        });
      }
    }
    if (resolved.status) {
      badges.push({
        label: resolved.status,
        bg: contrast.pillBg,
        border: contrast.pillBorder,
        color: contrast.textSecondary,
      });
    }
    if (resolved.scanlationGroup) {
      badges.push({
        label: resolved.scanlationGroup,
        bg: contrast.pillBg,
        border: contrast.pillBorder,
        color: contrast.textSecondary,
      });
    }
    if (resolved.ageRating) {
      badges.push({
        label: `${labels.ageRatingPrefix}: ${resolved.ageRating}`,
        bg: contrast.pillBg,
        border: contrast.pillBorder,
        color: contrast.textPrimary,
      });
    }

    // Reserve minimum vertical space for personalNote when present so high textScale (1.25)
    // with multiple badge + tag rows never overflows or silently drops the user's note.
    const hasPersonalNote = resolved.personalNoteDisplayed.length > 0;
    const minReservedNoteH = hasPersonalNote
      ? Math.max(Math.round(height * 0.105), Math.round(layout.noteFontSize * 2.9))
      : 0;
    const maxMetaBottomY = height - layout.padY - minReservedNoteH;

    if (badges.length > 0) {
      const pillFont = `600 ${layout.metaFontSize.toFixed(2)}px ${FONT_STACK}`;
      ctx.font = pillFont;
      const pillPadX = layout.metaFontSize * 0.72;
      const pillH = layout.metaFontSize * 1.9;
      const pillGapX = layout.metaFontSize * 0.45;
      const pillGapY = layout.metaFontSize * 0.42;

      const rows: { badge: MetaBadge; w: number }[][] = [[]];
      let rowW = 0;
      for (const badge of badges) {
        const measured = Math.min(
          contentMaxWidth,
          ctx.measureText(badge.label).width + pillPadX * 2
        );
        const needed = rowW === 0 ? measured : rowW + pillGapX + measured;
        if (needed > contentMaxWidth && rows[rows.length - 1].length > 0) {
          rows.push([{ badge, w: measured }]);
          rowW = measured;
        } else {
          rows[rows.length - 1].push({ badge, w: measured });
          rowW = needed;
        }
      }

      const maxBadgeRows =
        hasPersonalNote &&
        resolved.selectedTags.length > 0 &&
        cursorY + (pillH + pillGapY) * 2 + layout.tagFontSize * 2.1 > maxMetaBottomY
          ? 1
          : 2;

      for (const row of rows.slice(0, maxBadgeRows)) {
        if (cursorY + pillH > maxMetaBottomY && rows.indexOf(row) > 0) break;
        const totalRowW =
          row.reduce((acc, item) => acc + item.w, 0) +
          pillGapX * Math.max(0, row.length - 1);
        let rx = centerX - totalRowW / 2;
        for (const item of row) {
          drawPill(ctx, rx, cursorY, item.w, pillH, item.badge.label, {
            bg: item.badge.bg,
            border: item.badge.border,
            color: item.badge.color,
            font: pillFont,
            shadow: resolved.dropShadowsEnabled,
            cardWidth: width,
          });
          rx += item.w + pillGapX;
        }
        cursorY += pillH + pillGapY;
      }
      cursorY += layout.sectionGap * (hasPersonalNote ? 0.3 : 0.45);
    }

    // 6b. Compact selectable tags
    if (resolved.selectedTags.length > 0) {
      const tagFont = `600 ${layout.tagFontSize.toFixed(2)}px ${FONT_STACK}`;
      ctx.font = tagFont;
      const tagPadX = layout.tagFontSize * 0.65;
      const tagH = layout.tagFontSize * 1.75;
      const tagGapX = layout.tagFontSize * 0.42;
      const tagGapY = layout.tagFontSize * 0.38;

      const rows: { tag: string; w: number }[][] = [[]];
      let rowW = 0;
      for (const tag of resolved.selectedTags) {
        const measured = Math.min(
          contentMaxWidth * 0.48,
          ctx.measureText(tag).width + tagPadX * 2
        );
        const needed = rowW === 0 ? measured : rowW + tagGapX + measured;
        if (needed > contentMaxWidth && rows[rows.length - 1].length > 0) {
          rows.push([{ tag, w: measured }]);
          rowW = measured;
        } else {
          rows[rows.length - 1].push({ tag, w: measured });
          rowW = needed;
        }
      }

      const maxTagRows =
        hasPersonalNote && cursorY + (tagH + tagGapY) * 2 > maxMetaBottomY ? 1 : 2;

      for (const row of rows.slice(0, maxTagRows)) {
        if (cursorY + tagH > maxMetaBottomY && rows.indexOf(row) > 0) break;
        const totalRowW =
          row.reduce((acc, item) => acc + item.w, 0) +
          tagGapX * Math.max(0, row.length - 1);
        let rx = centerX - totalRowW / 2;
        for (const item of row) {
          drawPill(ctx, rx, cursorY, item.w, tagH, item.tag, {
            bg: contrast.pillBg,
            border: contrast.pillBorder,
            color: contrast.textSecondary,
            font: tagFont,
            shadow: resolved.dropShadowsEnabled,
            cardWidth: width,
          });
          rx += item.w + tagGapX;
        }
        cursorY += tagH + tagGapY;
      }
      cursorY += layout.sectionGap * (hasPersonalNote ? 0.3 : 0.45);
    }

    // 6c. Personal Review / Note block
    if (hasPersonalNote) {
      const remainingH = height - layout.padY - cursorY;
      const minNoteFont = width * 0.022;
      const notePadX = Math.round(width * 0.042);
      const notePadY = Math.max(6, Math.min(Math.round(height * 0.016), Math.floor(remainingH * 0.14)));
      const effectiveNoteFontSize = Math.max(
        minNoteFont,
        Math.min(layout.noteFontSize, (remainingH - notePadY * 2) / 2.65)
      );
      if (remainingH > effectiveNoteFontSize * 1.65) {
        const noteLineH = effectiveNoteFontSize * 1.28;
        const maxNoteLines = Math.max(
          1,
          Math.min(5, Math.floor((remainingH - notePadY * 2) / noteLineH))
        );

        ctx.save();
        ctx.font = `500 ${effectiveNoteFontSize.toFixed(2)}px ${FONT_STACK}`;
        const noteLines = wrapTextLines(
          ctx,
          resolved.personalNoteDisplayed,
          contentMaxWidth - notePadX * 2,
          maxNoteLines
        );
        const boxH = Math.min(remainingH, noteLines.length * noteLineH + notePadY * 2);
        const boxR = Math.round(width * 0.032);

        if (resolved.dropShadowsEnabled) {
          ctx.shadowColor = FIXED_DROP_SHADOW_PRESET.elementColor;
          ctx.shadowBlur = width * FIXED_DROP_SHADOW_PRESET.elementBlurRatio;
          ctx.shadowOffsetY = width * FIXED_DROP_SHADOW_PRESET.elementOffsetYRatio;
        }
        traceRoundedRect(ctx, layout.padX, cursorY, contentMaxWidth, boxH, boxR);
        ctx.fillStyle = contrast.panelBg;
        ctx.fill();
        ctx.shadowColor = "transparent";
        ctx.shadowBlur = 0;
        ctx.shadowOffsetY = 0;

        ctx.strokeStyle = contrast.panelBorder;
        ctx.lineWidth = Math.max(1, width * 0.0016);
        ctx.stroke();

        ctx.fillStyle = contrast.textPrimary;
        ctx.textAlign = "center";
        ctx.textBaseline = "top";
        let ty = cursorY + notePadY;
        for (const line of noteLines) {
          ctx.fillText(line, centerX, ty);
          ty += noteLineH;
        }
        ctx.restore();
      }
    }
  }

  // 7. Outer card edge rim + subtle baked RGB chromatic aberration on Static export
  if (resolved.bakeChromaticAberration) {
    const edgeDx = Math.max(1.2, width * 0.0022);
    ctx.save();
    ctx.lineWidth = Math.max(1.5, width * 0.003);
    traceRoundedRect(
      ctx,
      edgeDx,
      edgeDx * 0.5,
      width - edgeDx * 2,
      height - edgeDx,
      layout.cardRadius - edgeDx
    );
    ctx.strokeStyle = "rgba(56, 189, 248, 0.34)";
    ctx.stroke();

    traceRoundedRect(
      ctx,
      edgeDx * 1.8,
      edgeDx * 0.5,
      width - edgeDx * 2.8,
      height - edgeDx,
      layout.cardRadius - edgeDx
    );
    ctx.strokeStyle = "rgba(244, 63, 94, 0.32)";
    ctx.stroke();
    ctx.restore();
  }

  ctx.save();
  traceRoundedRect(ctx, 1, 1, width - 2, height - 2, layout.cardRadius - 1);
  ctx.strokeStyle = contrast.cardBorder;
  ctx.lineWidth = Math.max(1.5, width * 0.0024);
  ctx.stroke();
  ctx.restore();

  ctx.restore();

  // Final optical outer-edge RGB channel fringe baked on Static PNG export
  if (resolved.bakeChromaticAberration) {
    bakeEdgeChromaticAberration(ctx, width, height);
  }
}
